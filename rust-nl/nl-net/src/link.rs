//! One TCP connection carrying messages. A reader thread decodes what
//! arrives; `poll` hands it over without blocking.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use crate::protocol::{DecodeError, MAX_FRAME_BYTES, Message, decode, encode};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloseReason {
    /// The other end closed the connection.
    Ended,
    Io(io::ErrorKind),
    FrameTooLong(usize),
    Decode(DecodeError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkEvent {
    Message(Message),
    /// The last event a link reports.
    Closed(CloseReason),
}

pub struct Link {
    stream: TcpStream,
    events: Receiver<LinkEvent>,
    closed: bool,
}

impl Link {
    pub fn new(stream: TcpStream) -> io::Result<Self> {
        stream.set_nodelay(true)?;
        stream.set_nonblocking(false)?;
        let reader = stream.try_clone()?;
        let (sender, events) = mpsc::channel();
        thread::Builder::new()
            .name("nl-net-link".to_string())
            .spawn(move || read_until_closed(reader, sender))?;
        Ok(Self {
            stream,
            events,
            closed: false,
        })
    }

    /// Blocks until the whole message is written.
    pub fn send(&self, message: &Message) -> io::Result<()> {
        let frame = encode(message).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        (&self.stream).write_all(&frame)
    }

    pub fn poll(&mut self) -> Option<LinkEvent> {
        if self.closed {
            return None;
        }
        let event = match self.events.try_recv() {
            Ok(event) => event,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => LinkEvent::Closed(CloseReason::Ended),
        };
        if matches!(event, LinkEvent::Closed(_)) {
            self.closed = true;
        }
        Some(event)
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

fn read_until_closed(mut stream: TcpStream, events: mpsc::Sender<LinkEvent>) {
    loop {
        let event = match read_message(&mut stream) {
            Ok(message) => LinkEvent::Message(message),
            Err(reason) => LinkEvent::Closed(reason),
        };
        let closed = matches!(event, LinkEvent::Closed(_));
        if events.send(event).is_err() || closed {
            return;
        }
    }
}

fn read_message(stream: &mut TcpStream) -> Result<Message, CloseReason> {
    let mut length = [0; 2];
    stream.read_exact(&mut length).map_err(close_reason)?;
    let length = usize::from(u16::from_be_bytes(length));
    if length > MAX_FRAME_BYTES {
        return Err(CloseReason::FrameTooLong(length));
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).map_err(close_reason)?;
    decode(&body).map_err(CloseReason::Decode)
}

fn close_reason(error: io::Error) -> CloseReason {
    match error.kind() {
        io::ErrorKind::UnexpectedEof => CloseReason::Ended,
        kind => CloseReason::Io(kind),
    }
}
