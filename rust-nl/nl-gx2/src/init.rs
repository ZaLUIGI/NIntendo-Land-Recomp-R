//! Parsing GX2Init attribute lists and validating command-buffer pool bounds.

use crate::memory::{read_be32, refuse};
use nl_guest::{Fault, Memory, NlAccess};

const DEFAULT_COMMAND_BUFFER_SIZE: u32 = 0x0040_0000;
const MINIMUM_COMMAND_BUFFER_SIZE: u32 = 0x2000;
const DEFAULT_APP_IO_STACK_SIZE: u32 = 0x1000;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NlGx2InitParams {
    pub command_buffer_base: u32,
    pub command_buffer_size: u32,
    pub app_io_stack_base: u32,
    pub app_io_stack_size: u32,
    pub argc: u32,
    pub argv: u32,
    pub profile_mode: u32,
    pub toss_stage: u32,
}

pub fn parse_init(
    memory: &mut dyn Memory,
    attributes: u32,
) -> Result<NlGx2InitParams, Fault> {
    let mut params = NlGx2InitParams {
        command_buffer_size: DEFAULT_COMMAND_BUFFER_SIZE,
        app_io_stack_size: DEFAULT_APP_IO_STACK_SIZE,
        ..Default::default()
    };

    let mut cursor = attributes;
    while cursor != 0 {
        let id = read_be32(memory, cursor)?;
        if id == 0 {
            break;
        }
        let value = read_be32(memory, cursor.wrapping_add(4))?;
        match id {
            1 => params.command_buffer_base = value,
            2 => params.command_buffer_size = value,
            7 => params.argc = value,
            8 => params.argv = value,
            9 => params.profile_mode = value,
            10 => params.toss_stage = value,
            11 => params.app_io_stack_size = value,
            _ => {}
        }
        cursor = cursor.wrapping_add(8);
    }

    if params.command_buffer_size < MINIMUM_COMMAND_BUFFER_SIZE {
        params.command_buffer_size = MINIMUM_COMMAND_BUFFER_SIZE;
    }
    let base = u64::from(params.command_buffer_base);
    let size = u64::from(params.command_buffer_size);
    let stack_size = u64::from(params.app_io_stack_size);
    if params.command_buffer_base == 0 || stack_size > size || base + size > 0x1_0000_0000 {
        return Err(refuse(
            memory,
            "invalid GX2 command buffer pool",
            params.command_buffer_base,
            NlAccess::Write,
        ));
    }
    memory.check(
        params.command_buffer_base,
        params.command_buffer_size,
        NlAccess::Write,
    )?;

    let unaligned_stack = base + size - stack_size;
    let stack_base = (unaligned_stack + 63) & !63;
    let end = base + size;
    if stack_base > end {
        return Err(refuse(
            memory,
            "invalid GX2 AppIo stack",
            params.command_buffer_base,
            NlAccess::Write,
        ));
    }
    params.app_io_stack_base = stack_base as u32;
    params.app_io_stack_size = (end - stack_base) as u32;
    params.command_buffer_size = (stack_base - base) as u32;
    Ok(params)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::write_be32;
    use nl_guest::testing::{BASE, Ram};

    #[test]
    fn parses_pool_and_aligns_app_io_stack() {
        let mut ram = Ram(vec![0; 0x8000]);
        let pool = BASE + 0x1000;
        let attrs = [1, pool, 2, 0x3000, 11, 0x500, 7, 2, 9, 3, 0];
        for (i, word) in attrs.into_iter().enumerate() {
            write_be32(&mut ram, BASE + i as u32 * 4, word).unwrap();
        }
        let params = parse_init(&mut ram, BASE).unwrap();
        assert_eq!(params.command_buffer_base, pool);
        assert_eq!(params.app_io_stack_base % 64, 0);
        assert_eq!(params.command_buffer_size + params.app_io_stack_size, 0x3000);
        assert_eq!((params.argc, params.profile_mode), (2, 3));
    }

    #[test]
    fn rejects_zero_base_and_oversized_stack() {
        let mut ram = Ram(vec![0; 0x100]);
        write_be32(&mut ram, BASE, 0).unwrap();
        assert!(parse_init(&mut ram, BASE).is_err());
        let attrs = [1, BASE + 0x40, 2, 0x2000, 11, 0x3000, 0];
        for (i, word) in attrs.into_iter().enumerate() {
            write_be32(&mut ram, BASE + i as u32 * 4, word).unwrap();
        }
        assert!(parse_init(&mut ram, BASE).is_err());
    }
}
