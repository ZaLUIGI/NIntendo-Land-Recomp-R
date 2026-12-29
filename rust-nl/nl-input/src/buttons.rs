//! Button bits of the GamePad's `hold` word and of the Wii Remote's.

pub mod gamepad {
    pub const A: u32 = 0x8000;
    pub const B: u32 = 0x4000;
    pub const X: u32 = 0x2000;
    pub const Y: u32 = 0x1000;
    pub const PLUS: u32 = 0x0008;
    pub const MINUS: u32 = 0x0004;
    pub const HOME: u32 = 0x0002;
    pub const L: u32 = 0x0020;
    pub const R: u32 = 0x0010;
    pub const ZL: u32 = 0x0080;
    pub const ZR: u32 = 0x0040;
    pub const STICK_L: u32 = 0x0004_0000;
    pub const STICK_R: u32 = 0x0002_0000;
    pub const UP: u32 = 0x0200;
    pub const DOWN: u32 = 0x0100;
    pub const LEFT: u32 = 0x0800;
    pub const RIGHT: u32 = 0x0400;
    /// Set while the left stick is pushed past half way in a direction.
    pub const STICK_UP: u32 = 0x1000_0000;
    pub const STICK_DOWN: u32 = 0x0800_0000;
    pub const STICK_LEFT: u32 = 0x4000_0000;
    pub const STICK_RIGHT: u32 = 0x2000_0000;
    pub const R_STICK_UP: u32 = 0x0100_0000;
    pub const R_STICK_DOWN: u32 = 0x0080_0000;
    pub const R_STICK_LEFT: u32 = 0x0400_0000;
    pub const R_STICK_RIGHT: u32 = 0x0200_0000;
}

pub mod remote {
    pub const LEFT: u32 = 0x0001;
    pub const RIGHT: u32 = 0x0002;
    pub const DOWN: u32 = 0x0004;
    pub const UP: u32 = 0x0008;
    pub const PLUS: u32 = 0x0010;
    pub const TWO: u32 = 0x0100;
    pub const ONE: u32 = 0x0200;
    pub const B: u32 = 0x0400;
    pub const A: u32 = 0x0800;
    pub const MINUS: u32 = 0x1000;
    pub const NUNCHUK_Z: u32 = 0x2000;
    pub const NUNCHUK_C: u32 = 0x4000;
    pub const HOME: u32 = 0x8000;
}
