//! Messages on the error output, each switched on by its environment variable.

use std::sync::OnceLock;

use nl_guest::{Fault, Guest};

use crate::gpu_state::NlGx2State;

fn set(name: &str, cell: &OnceLock<bool>) -> bool {
    *cell.get_or_init(|| std::env::var_os(name).is_some())
}

fn uniforms() -> bool {
    static SET: OnceLock<bool> = OnceLock::new();
    set("NWIIU_UNIFORM_TRACE", &SET)
}

pub fn display_lists() -> bool {
    static SET: OnceLock<bool> = OnceLock::new();
    set("NWIIU_DL_TRACE", &SET)
}

pub fn pools() -> bool {
    static SET: OnceLock<bool> = OnceLock::new();
    set("NWIIU_POOL_TRACE", &SET)
}

/// Whether an upload reaches the constants c3 and c4.
fn watched(offset: u32, count: u32) -> bool {
    offset < 20 && offset.wrapping_add(count) > 12
}

pub fn recorded_uniforms(pc: u32, lr: u32, arguments: &[u32; 8]) {
    let [offset, count, data, ..] = *arguments;
    if uniforms() && watched(offset, count) {
        eprintln!(
            "VS-RECORD pc={pc:08X} lr={lr:08X} data={data:08X} offset={offset} count={count}"
        );
    }
}

pub fn set_uniforms(guest: &Guest, state: &NlGx2State) {
    let (offset, count, data) = (guest.gpr[3], guest.gpr[4], guest.gpr[5]);
    if uniforms() && watched(offset, count) {
        let c = &state.vertex_uniform_registers[12..20];
        eprintln!(
            "VS-UNIFORM draw#{} lr={:08X} data={data:08X} offset={offset} count={count} \
             c3={:08X},{:08X},{:08X},{:08X} c4={:08X},{:08X},{:08X},{:08X}",
            state.draw_count, guest.lr, c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]
        );
    }
}

pub fn uniform_block(guest: &Guest, draw: u64) -> Result<(), Fault> {
    if !uniforms() {
        return Ok(());
    }
    let (index, size, address) = (guest.gpr[3], guest.gpr[4], guest.gpr[5]);
    eprint!("VS-BLOCK draw#{draw} index={index} size={size} address={address:08X}");
    for word in 0..(size / 4).min(24) {
        eprint!(" {:08X}", guest.read_word(address.wrapping_add(word * 4))?);
    }
    eprintln!();
    Ok(())
}
