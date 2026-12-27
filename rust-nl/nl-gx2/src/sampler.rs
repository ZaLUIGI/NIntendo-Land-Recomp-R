//! GX2 sampler register packing.

use crate::memory::{SAMPLER_BYTES, read_be32, set_field, write_be32};
use nl_guest::{Fault, Memory, NlAccess};

pub fn init_sampler(
    memory: &mut dyn Memory,
    sampler: u32,
    clamp_mode: u32,
    min_mag_filter: u32,
) -> Result<(), Fault> {
    let mut word0 = 0;
    word0 = set_field(word0, clamp_mode, 0, 3);
    word0 = set_field(word0, clamp_mode, 3, 3);
    word0 = set_field(word0, clamp_mode, 6, 3);
    word0 = set_field(word0, min_mag_filter, 9, 3);
    word0 = set_field(word0, min_mag_filter, 12, 3);

    let word1 = set_field(0, 1023, 10, 10);
    let word2 = set_field(0, 1, 31, 1);

    memory.check(sampler, SAMPLER_BYTES, NlAccess::Write)?;
    write_be32(memory, sampler, word0)?;
    write_be32(memory, sampler.wrapping_add(0x04), word1)?;
    write_be32(memory, sampler.wrapping_add(0x08), word2)
}

pub fn init_sampler_clamping(
    memory: &mut dyn Memory,
    sampler: u32,
    clamp_x: u32,
    clamp_y: u32,
    clamp_z: u32,
) -> Result<(), Fault> {
    memory.check(sampler, 4, NlAccess::Write)?;
    let mut word0 = read_be32(memory, sampler)? & !0x1FF;
    word0 = set_field(word0, clamp_x & 0x7, 0, 3);
    word0 = set_field(word0, clamp_y & 0x7, 3, 3);
    word0 = set_field(word0, clamp_z & 0x7, 6, 3);
    write_be32(memory, sampler, word0)
}

pub fn init_sampler_xy_filter(
    memory: &mut dyn Memory,
    sampler: u32,
    filter_mag: u32,
    filter_min: u32,
    max_aniso: u32,
) -> Result<(), Fault> {
    memory.check(sampler, 4, NlAccess::Write)?;
    let mut word0 = read_be32(memory, sampler)? & !((0x7 << 9) | (0x7 << 12) | (0x7 << 19));
    word0 = set_field(word0, filter_mag & 0x7, 9, 3);
    word0 = set_field(word0, filter_min & 0x7, 12, 3);
    word0 = set_field(word0, max_aniso & 0x7, 19, 3);
    write_be32(memory, sampler, word0)
}

pub fn init_sampler_zm_filter(
    memory: &mut dyn Memory,
    sampler: u32,
    filter_z: u32,
    filter_mip: u32,
) -> Result<(), Fault> {
    memory.check(sampler, 4, NlAccess::Write)?;
    let mut word0 = read_be32(memory, sampler)? & !((0x3 << 15) | (0x3 << 17));
    word0 = set_field(word0, filter_z & 0x3, 15, 2);
    word0 = set_field(word0, filter_mip & 0x3, 17, 2);
    write_be32(memory, sampler, word0)
}

pub fn init_sampler_lod(
    memory: &mut dyn Memory,
    sampler: u32,
    lod_min: f64,
    lod_max: f64,
    lod_bias: f64,
) -> Result<(), Fault> {
    let lod_min = (lod_min as f32).clamp(0.0, 16.0);
    let lod_max = (lod_max as f32).clamp(0.0, 16.0);
    let lod_bias = (lod_bias as f32).clamp(-32.0, 32.0);

    let min_lod = ((lod_min * 64.0) as u32).min(0x3FF);
    let max_lod = ((lod_max * 64.0) as u32).min(0x3FF);
    let lod_bias_bits = ((lod_bias * 64.0) as i32 as u32) & 0xFFF;

    memory.check(sampler.wrapping_add(0x04), 4, NlAccess::Write)?;
    let mut word1 = 0;
    word1 = set_field(word1, min_lod, 0, 10);
    word1 = set_field(word1, max_lod, 10, 10);
    word1 = set_field(word1, lod_bias_bits, 20, 12);
    write_be32(memory, sampler.wrapping_add(0x04), word1)
}

pub fn init_sampler_depth_compare(
    memory: &mut dyn Memory,
    sampler: u32,
    depth_compare: u32,
) -> Result<(), Fault> {
    memory.check(sampler, 4, NlAccess::Write)?;
    let mut word0 = read_be32(memory, sampler)? & !(0x7 << 26);
    word0 = set_field(word0, depth_compare & 0x7, 26, 3);
    write_be32(memory, sampler, word0)
}

pub fn init_sampler_border_type(
    memory: &mut dyn Memory,
    sampler: u32,
    border_type: u32,
) -> Result<(), Fault> {
    memory.check(sampler, 4, NlAccess::Write)?;
    let mut word0 = read_be32(memory, sampler)? & !(0x3 << 22);
    word0 = set_field(word0, border_type & 0x3, 22, 2);
    write_be32(memory, sampler, word0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nl_guest::testing::{BASE, Ram};

    #[test]
    fn init_and_modify_preserve_untouched_bits() {
        let mut ram = Ram(vec![0; 0x20]);
        init_sampler(&mut ram, BASE, 2, 1).unwrap();
        assert_eq!(read_be32(&ram, BASE + 4).unwrap(), 1023 << 10);
        assert_eq!(read_be32(&ram, BASE + 8).unwrap(), 1 << 31);
        init_sampler_clamping(&mut ram, BASE, 1, 3, 4).unwrap();
        init_sampler_xy_filter(&mut ram, BASE, 0, 1, 2).unwrap();
        init_sampler_zm_filter(&mut ram, BASE, 1, 2).unwrap();
        init_sampler_border_type(&mut ram, BASE, 3).unwrap();
        init_sampler_depth_compare(&mut ram, BASE, 5).unwrap();
        let word0 = read_be32(&ram, BASE).unwrap();
        assert_eq!(word0 & 0x7, 1);
        assert_eq!((word0 >> 3) & 0x7, 3);
        assert_eq!((word0 >> 6) & 0x7, 4);
        assert_eq!((word0 >> 9) & 0x7, 0);
        assert_eq!((word0 >> 12) & 0x7, 1);
        assert_eq!((word0 >> 15) & 0x3, 1);
        assert_eq!((word0 >> 17) & 0x3, 2);
        assert_eq!((word0 >> 19) & 0x7, 2);
        assert_eq!((word0 >> 22) & 0x3, 3);
        assert_eq!((word0 >> 26) & 0x7, 5);
        init_sampler_lod(&mut ram, BASE, 1.0, 20.0, -1.5).unwrap();
        let word1 = read_be32(&ram, BASE + 4).unwrap();
        assert_eq!(word1 & 0x3FF, 64);
        assert_eq!((word1 >> 10) & 0x3FF, 0x3FF);
        assert_eq!((word1 >> 20) & 0xFFF, ((-96i32) as u32) & 0xFFF);
    }
}
