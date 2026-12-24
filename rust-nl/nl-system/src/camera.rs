//! The GamePad camera, which sees black. Each surface a title hands over is
//! filled and reported back at 30 frames per second.

use nl_guest::{Call, Fault, Guest, Module, NlAccess};

use crate::TICKS_PER_SECOND;

const FRAME_TICKS: u64 = TICKS_PER_SECOND / 30;
const FRAME_SLOTS: usize = 8;
/// Room for the console's alarm structure. Each frame's event lies in one.
const SLOT_SIZE: u32 = 0x58;
const WORK_SIZE: u32 = FRAME_SLOTS as u32 * SLOT_SIZE;
const BLACK_LUMA: u8 = 0x10;
const NEUTRAL_CHROMA: u8 = 0x80;
const FRAME_DECODED: u32 = 0;

const HANDLE: u32 = 1;
const SUCCESS: i32 = 0;
const INVALID_ARGUMENT: i32 = -1;
const QUEUE_FULL: i32 = -5;
const INVALID_HANDLE: i32 = -8;

#[derive(Clone, Copy)]
struct Surface {
    data: u32,
    size: u32,
}

struct Session {
    work: u32,
    handler: u32,
    due: [u64; FRAME_SLOTS],
    last_due: u64,
    next_slot: usize,
}

#[derive(Default)]
pub struct Camera {
    session: Option<Session>,
    open: bool,
    /// Surfaces handed over before the camera was opened.
    waiting: Vec<Surface>,
}

pub fn library() -> Module<Camera> {
    Module::new("camera", CALLS)
}

static CALLS: &[Call<Camera>] = &[
    Call {
        symbol: "CAMGetMemReq",
        run: |_, guest| guest.answer(WORK_SIZE),
    },
    Call {
        symbol: "CAMInit",
        run: init,
    },
    Call {
        symbol: "CAMOpen",
        run: |camera, guest| camera.with_handle(guest, Camera::open),
    },
    Call {
        symbol: "CAMClose",
        run: |camera, guest| camera.with_handle(guest, Camera::close),
    },
    Call {
        symbol: "CAMExit",
        run: |camera, guest| camera.with_handle(guest, Camera::exit),
    },
    Call {
        symbol: "CAMSubmitTargetSurface",
        run: |camera, guest| camera.with_handle(guest, Camera::submit),
    },
];

fn init(camera: &mut Camera, guest: &mut Guest) -> Result<(), Fault> {
    let error = guest.gpr[5];
    let result = camera.init(guest)?;
    if error != 0 {
        guest.write_word(error, result as u32)?;
    }
    guest.answer(if result == SUCCESS { HANDLE } else { u32::MAX })
}

impl Camera {
    fn init(&mut self, guest: &mut Guest) -> Result<i32, Fault> {
        let info = guest.gpr[4];
        if info == 0 || self.session.is_some() {
            return Ok(INVALID_ARGUMENT);
        }
        let size = guest.read_word(info.wrapping_add(0x0C))?;
        let work = guest.read_word(info.wrapping_add(0x10))?;
        let handler = guest.read_word(info.wrapping_add(0x14))?;
        if work == 0 || size < WORK_SIZE || handler == 0 {
            return Ok(INVALID_ARGUMENT);
        }
        guest.memory.check(work, WORK_SIZE, NlAccess::Write)?;
        self.session = Some(Session {
            work,
            handler,
            due: [0; FRAME_SLOTS],
            last_due: 0,
            next_slot: 0,
        });
        Ok(SUCCESS)
    }

    fn with_handle(
        &mut self,
        guest: &mut Guest,
        run: fn(&mut Self, &mut Guest) -> Result<i32, Fault>,
    ) -> Result<(), Fault> {
        let known = self.session.is_some() && guest.gpr[3] == HANDLE;
        let result = if known {
            run(self, guest)?
        } else {
            INVALID_HANDLE
        };
        guest.answer(result as u32)
    }

    fn open(&mut self, guest: &mut Guest) -> Result<i32, Fault> {
        self.open = true;
        if let Some(session) = &mut self.session {
            for surface in self.waiting.drain(..) {
                session.schedule(guest, surface)?;
            }
        }
        Ok(SUCCESS)
    }

    fn close(&mut self, guest: &mut Guest) -> Result<i32, Fault> {
        self.open = false;
        self.waiting.clear();
        if let Some(session) = &mut self.session {
            for slot in 0..FRAME_SLOTS {
                guest.console.disarm_alarm(session.event(slot));
            }
            session.due = [0; FRAME_SLOTS];
        }
        Ok(SUCCESS)
    }

    fn exit(&mut self, guest: &mut Guest) -> Result<i32, Fault> {
        self.close(guest)?;
        self.session = None;
        Ok(SUCCESS)
    }

    fn submit(&mut self, guest: &mut Guest) -> Result<i32, Fault> {
        let target = guest.gpr[4];
        let Some(session) = self.session.as_mut().filter(|_| target != 0) else {
            return Ok(INVALID_ARGUMENT);
        };
        let size = guest.read_word(target)?;
        let data = guest.read_word(target.wrapping_add(4))?;
        guest.memory.check(data, size, NlAccess::Write)?;
        let surface = Surface { data, size };
        if self.open {
            if session.due[session.next_slot] > guest.console.ticks() {
                return Ok(QUEUE_FULL);
            }
            session.schedule(guest, surface)?;
        } else {
            if self.waiting.len() == FRAME_SLOTS {
                return Ok(QUEUE_FULL);
            }
            self.waiting.push(surface);
        }
        Ok(SUCCESS)
    }
}

impl Session {
    fn event(&self, slot: usize) -> u32 {
        self.work + slot as u32 * SLOT_SIZE
    }

    fn schedule(&mut self, guest: &mut Guest, surface: Surface) -> Result<(), Fault> {
        let event = self.event(self.next_slot);
        self.last_due = self.last_due.max(guest.console.ticks()) + FRAME_TICKS;
        self.due[self.next_slot] = self.last_due;
        self.next_slot = (self.next_slot + 1) % FRAME_SLOTS;

        let mut picture = vec![NEUTRAL_CHROMA; surface.size as usize];
        picture[..(surface.size / 3 * 2) as usize].fill(BLACK_LUMA);
        guest.memory.write(surface.data, &picture)?;
        for (index, word) in [FRAME_DECODED, surface.data, surface.size, 0]
            .into_iter()
            .enumerate()
        {
            guest.write_word(event + index as u32 * 4, word)?;
        }
        guest
            .console
            .arm_alarm(event, self.last_due, 0, self.handler);
        Ok(())
    }
}
