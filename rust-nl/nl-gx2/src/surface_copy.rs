//! `GX2CopySurface` between two surfaces in guest memory.

use nl_guest::{Fault, Memory, NlAccess};
use nl_surface::{NlSurface, NlSurfaceSlice, SURFACE_BYTES, copy_slice, view};

use crate::memory::refuse;

/// One level and slice of the surface structure at `address`.
#[derive(Clone, Copy)]
pub struct SliceOf {
    pub address: u32,
    pub level: u32,
    pub slice: u32,
}

fn refused(memory: &mut dyn Memory, reason: &str, address: u32) -> Fault {
    let reason = format!("GX2CopySurface: {reason}");
    refuse(memory, &reason, address, NlAccess::Read)
}

fn find_slice(
    memory: &mut dyn Memory,
    wanted: SliceOf,
) -> Result<(NlSurface, NlSurfaceSlice), Fault> {
    let mut bytes = [0u8; SURFACE_BYTES];
    if memory.read(wanted.address, &mut bytes).is_err() {
        return Err(refused(
            memory,
            "surface structure is not readable",
            wanted.address,
        ));
    }
    let found = NlSurface::from_guest(&bytes).and_then(|surface| {
        let slice = view(&surface, wanted.level, wanted.slice)?;
        Ok((surface, slice))
    });
    found.map_err(|reason| refused(memory, &reason, wanted.address))
}

/// Copies between two surfaces of the same element size, whatever their tile
/// modes.
pub fn copy_surface(
    memory: &mut dyn Memory,
    source: SliceOf,
    destination: SliceOf,
) -> Result<(), Fault> {
    let (from_surface, from) = find_slice(memory, source)?;
    let (to_surface, to) = find_slice(memory, destination)?;
    if from.tiling.bits != to.tiling.bits {
        let reason = format!(
            "formats {} and {} differ in size",
            from_surface.description.format, to_surface.description.format
        );
        return Err(refused(memory, &reason, source.address));
    }
    let mut input = vec![0; from.size as usize];
    let mut output = vec![0; to.size as usize];
    memory.read(from.address, &mut input)?;
    memory.read(to.address, &mut output)?;
    copy_slice(&from, &input, &to, &mut output)
        .map_err(|reason| refused(memory, &reason, source.address))?;
    memory.write(to.address, &output)
}
