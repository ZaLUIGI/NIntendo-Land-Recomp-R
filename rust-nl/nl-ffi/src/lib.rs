//! The C interface of the Nintendo Land core. The recompiled game reaches its
//! native functions through hooks that its profile binds to guest addresses.

mod guest;
mod native;
#[cfg(all(test, feature = "online"))]
mod online_tests;
mod session;
#[cfg(test)]
mod test_guest;

// The functions of these crates are part of the same library.
pub use native::{nl_native_frame_tick, nl_native_gamepad_read, nl_native_remote_read};

use nl_coreinit as _;
use nl_draw as _;
use nl_files as _;
use nl_guest as _;
use nl_gx2 as _;
use nl_kernel as _;
use nl_ppc as _;
use nl_render as _;
use nl_shader as _;
use nl_sound as _;
use nl_surface as _;
use nl_system as _;

/// Writes the player's own Mii, `FFLStoreData`, to `mii`. Returns false and
/// leaves the bytes alone when there is none.
///
/// # Safety
/// `mii` must point to 96 writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_account_mii(mii: *mut u8) -> bool {
    let Some(player) = session::player_mii() else {
        return false;
    };
    let bytes = player.as_bytes();
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), mii, bytes.len()) };
    true
}
