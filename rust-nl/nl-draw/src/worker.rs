//! The display works on a thread of its own, behind the game, as the
//! console's graphics chip does.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::thread::{Builder, JoinHandle};
use std::time::Instant;

use nl_guest::Memory;
use nl_gx2::Gx2;

use crate::capture::{Capture, Captured};
use crate::display::Display;
use crate::events::{Settings, draw_state};
use crate::stage_copy::{Changes, StageCopies};

/// The game's memory as the display's thread reads it.
pub type SharedMemory = Box<dyn Memory + Send>;

type Job = Box<dyn FnOnce(&mut Display, &mut dyn Memory) + Send>;

// The game waits when it is this far ahead.
const MOST_WAITING: usize = 2048;

struct Draw {
    shaders: (u32, u32),
    settings: Settings,
    changes: Changes,
    targets: Capture,
}

enum Command {
    Draw(Box<Draw>),
    Run(Job),
}

pub struct Worker {
    /// None once the thread is told to end.
    commands: Option<SyncSender<Command>>,
    /// Draws that are done, to be filled again.
    spent: Receiver<Box<Draw>>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    /// `open` runs on the new thread, which keeps the display to itself.
    pub fn start(
        open: impl FnOnce() -> Result<Display, String> + Send + 'static,
        memory: SharedMemory,
    ) -> Result<Self, String> {
        let (commands, waiting) = sync_channel(MOST_WAITING);
        let (done, spent) = channel();
        let (opened, answer) = channel();
        let work = move || match open() {
            Ok(display) => {
                let _ = opened.send(Ok(()));
                run(display, memory, &waiting, &done);
            }
            Err(why) => {
                let _ = opened.send(Err(why));
            }
        };
        let thread = Builder::new()
            .name("display".to_owned())
            .spawn(work)
            .map_err(|why| format!("cannot start the display's thread: {why}"))?;
        answer
            .recv()
            .unwrap_or_else(|_| Err("the display's thread ended".to_owned()))?;
        Ok(Self {
            commands: Some(commands),
            spent,
            thread: Some(thread),
        })
    }

    /// False once the thread has ended.
    fn send(&self, command: Command) -> bool {
        self.commands
            .as_ref()
            .is_some_and(|commands| commands.send(command).is_ok())
    }

    pub fn run(&self, job: impl FnOnce(&mut Display, &mut dyn Memory) + Send + 'static) -> bool {
        self.send(Command::Run(Box::new(job)))
    }

    /// Waits for everything sent so far and then for the answer, which is
    /// None once the thread has ended.
    pub fn ask<T: Send + 'static>(
        &self,
        question: impl FnOnce(&mut Display) -> T + Send + 'static,
    ) -> Option<T> {
        let (answer, answered) = channel();
        self.run(move |display, _| {
            let _ = answer.send(question(display));
        });
        answered.recv().ok()
    }

    /// `memory` holds the descriptions of the targets, which the game may
    /// change right after the call.
    pub fn draw(&self, gx2: &mut Gx2, memory: &dyn Memory, shaders: (u32, u32)) {
        let mut draw = match self.spent.try_recv() {
            Ok(mut draw) => {
                draw.settings = Settings::of(&gx2.state);
                draw
            }
            Err(_) => Box::new(Draw {
                shaders,
                settings: Settings::of(&gx2.state),
                changes: Changes::default(),
                targets: Capture::default(),
            }),
        };
        draw.shaders = shaders;
        draw.changes.take(gx2);
        draw.targets.take(memory, draw.settings.targets());
        self.send(Command::Draw(draw));
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.commands = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Shows the pictures that come due while the game sends nothing, and none
/// once it has ended.
fn next_command(display: &mut Display, waiting: &Receiver<Command>) -> Option<Command> {
    loop {
        let Some((due, is_frame)) = display.renderer.next_picture() else {
            return waiting.recv().ok();
        };
        let now = Instant::now();
        // The game waits for its own draws, so they go before anything that
        // can be left out.
        if now < due || !is_frame {
            match waiting.recv_timeout(due.saturating_duration_since(now)) {
                Ok(command) => return Some(command),
                Err(RecvTimeoutError::Disconnected) => return None,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        display.renderer.show_picture();
    }
}

fn run(
    mut display: Display,
    mut memory: SharedMemory,
    waiting: &Receiver<Command>,
    done: &Sender<Box<Draw>>,
) {
    let mut stages = StageCopies::default();
    while let Some(command) = next_command(&mut display, waiting) {
        display.keep_answering();
        match command {
            Command::Draw(draw) => {
                draw.changes.apply(&mut stages);
                let state = draw_state(&draw.settings, &stages);
                let memory = Captured::new(&draw.targets, &*memory);
                // SAFETY: the pointers lead into the draw and the stages, which
                // stay as they are until it is sent back.
                unsafe { display.draw(&memory, &state, draw.shaders) };
                let _ = done.send(draw);
            }
            Command::Run(job) => job(&mut display, &mut *memory),
        }
    }
}
