//! Sizes of the buffers the TV and the GamePad show.

const FORMAT_MASK: u32 = 0x3F;
const FORMAT_RGBA8: u32 = 0x1A;
const PIXEL_BYTES: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NlScanBuffer {
    pub width: u32,
    pub height: u32,
    pub size: u32,
    pub alignment: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NlScanError {
    Mode,
    Format,
    Buffering,
}

pub fn tv(mode: u32, format: u32, buffers: u32) -> Result<NlScanBuffer, NlScanError> {
    let (width, height) = match mode {
        1 => (640, 480),
        2 => (854, 480),
        3 | 4 => (1280, 720),
        5 => (1920, 1080),
        _ => return Err(NlScanError::Mode),
    };
    buffer(width, height, format, buffers)
}

pub fn gamepad(mode: u32, format: u32, buffers: u32) -> Result<NlScanBuffer, NlScanError> {
    match mode {
        1 | 2 => buffer(864, 480, format, buffers),
        _ => Err(NlScanError::Mode),
    }
}

fn buffer(width: u32, height: u32, format: u32, buffers: u32) -> Result<NlScanBuffer, NlScanError> {
    if format & FORMAT_MASK != FORMAT_RGBA8 {
        return Err(NlScanError::Format);
    }
    if !(1..=3).contains(&buffers) {
        return Err(NlScanError::Buffering);
    }
    Ok(NlScanBuffer {
        width,
        height,
        size: width * height * PIXEL_BYTES * buffers,
        alignment: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_match_the_console() {
        let wide = tv(5, 0x41A, 2).unwrap();
        assert_eq!(
            (wide.width, wide.height, wide.size),
            (1920, 1080, 0x00FD_2000)
        );
        let pad = gamepad(1, 0x1A, 2).unwrap();
        assert_eq!((pad.width, pad.height, pad.size), (864, 480, 0x0032_A000));
    }

    #[test]
    fn unknown_settings_are_named() {
        assert_eq!(tv(0, 0x1A, 2), Err(NlScanError::Mode));
        assert_eq!(tv(5, 0x19, 2), Err(NlScanError::Format));
        assert_eq!(tv(5, 0x1A, 0), Err(NlScanError::Buffering));
        assert_eq!(gamepad(3, 0x1A, 2), Err(NlScanError::Mode));
    }
}
