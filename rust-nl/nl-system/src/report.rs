//! The messages a title prints, and the one it stops with.

use std::io::Write;

use nl_guest::{Call, Fault, Guest, Module, NlAccess};

use crate::format::Field;

const LONGEST_TEXT: u32 = 1024;
const MOST_CALLERS: usize = 12;
const REGISTER_ARGUMENTS: usize = 8;
const STACK_ARGUMENTS: u32 = 8;

pub fn library() -> Module<()> {
    Module::new("coreinit", CALLS)
}

static CALLS: &[Call<()>] = &[
    Call {
        symbol: "OSReport",
        run: |_, guest| {
            print(&formatted(guest, 0)?);
            Ok(())
        },
    },
    // A va_list is not expanded, so only the format is shown.
    Call {
        symbol: "OSVReport",
        run: |_, guest| {
            print(&readable_text(guest, guest.gpr[3]));
            Ok(())
        },
    },
    Call {
        symbol: "OSConsoleWrite",
        run: |_, guest| {
            let mut text = readable_text(guest, guest.gpr[3]);
            text.truncate(guest.gpr[4] as usize);
            print(&text);
            Ok(())
        },
    },
    Call {
        symbol: "OSPanic",
        run: panic,
    },
];

/// Hands out variadic arguments in the order the PowerPC ABI passes them.
struct Arguments<'a, 'g> {
    guest: &'a Guest<'g>,
    next: usize,
    next_real: usize,
    stack: u32,
}

impl Arguments<'_, '_> {
    fn word(&mut self) -> Result<u32, Fault> {
        if self.next < REGISTER_ARGUMENTS {
            self.next += 1;
            return Ok(self.guest.gpr[2 + self.next]);
        }
        self.stack_word()
    }

    /// A 64-bit value starts in an odd register, or on 8 bytes of stack.
    fn double_word(&mut self) -> Result<u64, Fault> {
        self.next = self.next.next_multiple_of(2);
        if self.next >= REGISTER_ARGUMENTS {
            self.stack = self.stack.next_multiple_of(2);
        }
        let high = self.word()?;
        Ok(u64::from(high) << 32 | u64::from(self.word()?))
    }

    fn real(&mut self) -> Result<f64, Fault> {
        if self.next_real <= REGISTER_ARGUMENTS {
            self.next_real += 1;
            return Ok(f64::from_bits(self.guest.fpr[self.next_real - 1][0]));
        }
        self.stack = self.stack.next_multiple_of(2);
        let high = self.stack_word()?;
        let bits = u64::from(high) << 32 | u64::from(self.stack_word()?);
        Ok(f64::from_bits(bits))
    }

    fn stack_word(&mut self) -> Result<u32, Fault> {
        let offset = STACK_ARGUMENTS + 4 * self.stack;
        self.stack += 1;
        self.guest.read_word(self.guest.gpr[1].wrapping_add(offset))
    }
}

fn print(text: &[u8]) {
    // A title must not stop because nobody reads its messages.
    let _ = std::io::stderr().write_all(text);
}

/// The text at `address`, up to its end or the first unreadable byte.
fn readable_text(guest: &Guest, address: u32) -> Vec<u8> {
    let mut text = Vec::new();
    for offset in 0..LONGEST_TEXT {
        let mut byte = [0];
        let read = guest.memory.read(address.wrapping_add(offset), &mut byte);
        if read.is_err() || byte[0] == 0 {
            break;
        }
        text.push(byte[0]);
    }
    text
}

/// Expands the format string that is argument `position` of the call.
pub fn formatted(guest: &Guest, position: usize) -> Result<Vec<u8>, Fault> {
    let format = readable_text(guest, guest.gpr[3 + position]);
    let mut arguments = Arguments {
        guest,
        next: position + 1,
        next_real: 1,
        stack: 0,
    };
    let mut output = Vec::with_capacity(format.len());
    let mut characters = format.into_iter();
    while let Some(character) = characters.next() {
        if character == b'%' {
            convert(&mut characters, &mut arguments, &mut output)?;
        } else {
            output.push(character);
        }
    }
    Ok(output)
}

fn convert(
    format: &mut impl Iterator<Item = u8>,
    arguments: &mut Arguments,
    output: &mut Vec<u8>,
) -> Result<(), Fault> {
    let mut field = Field::default();
    let mut longs = 0;
    let kind = loop {
        match format.next() {
            None => break b'%',
            Some(b'l') => longs += 1,
            Some(b'h' | b'z') => {}
            Some(b'*') => field.accept_argument(arguments.word()? as i32),
            Some(character) if field.accept(character) => {}
            Some(character) => break character,
        }
    };
    let text = match kind {
        b's' => {
            let address = arguments.word()?;
            field.text(&readable_text(arguments.guest, address))
        }
        b'c' => field.character(arguments.word()? as u8),
        b'f' | b'e' | b'E' | b'g' | b'G' => field.real(kind, arguments.real()?),
        b'd' | b'i' if longs > 1 => field.signed(arguments.double_word()? as i64),
        b'd' | b'i' => field.signed(i64::from(arguments.word()? as i32)),
        b'u' | b'x' | b'X' | b'o' | b'p' if longs > 1 => {
            field.unsigned(kind, arguments.double_word()?)
        }
        b'u' | b'x' | b'X' | b'o' | b'p' => field.unsigned(kind, u64::from(arguments.word()?)),
        _ => vec![kind],
    };
    output.extend(text);
    Ok(())
}

fn panic(_: &mut (), guest: &mut Guest) -> Result<(), Fault> {
    let file = guest.gpr[3];
    let reason = format!(
        "guest called OSPanic: {} ({}:{}), called by{}",
        String::from_utf8_lossy(&formatted(guest, 2)?),
        String::from_utf8_lossy(&readable_text(guest, file)),
        guest.gpr[4],
        callers(guest),
    );
    Err(guest.memory.refuse(&reason, file, NlAccess::Execute))
}

/// The return addresses on the stack, from the innermost call out.
fn callers(guest: &Guest) -> String {
    let mut chain = format!(" {:08X}", guest.lr);
    let mut frame = guest.gpr[1];
    for _ in 0..MOST_CALLERS {
        match guest.read_word(frame) {
            Ok(0) | Err(_) => break,
            Ok(outer) => frame = outer,
        }
        let Ok(address) = guest.read_word(frame.wrapping_add(4)) else {
            break;
        };
        chain += &format!(" {address:08X}");
    }
    chain
}
