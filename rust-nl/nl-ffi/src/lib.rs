//! The C interface of the Nintendo Land core. The recompiled game reaches
//! these functions through hooks that its profile binds to guest addresses.

mod guest;
#[cfg(all(test, feature = "online"))]
mod online_tests;
mod session;
#[cfg(test)]
mod test_guest;

pub use guest::NlGuest;

// The functions of these crates are part of the same library.
use nl_coreinit as _;
use nl_draw as _;
use nl_files as _;
use nl_guest as _;
use nl_gx2 as _;
use nl_kernel as _;
use nl_machine as _;
use nl_ppc as _;
use nl_recompiler as _;
use nl_render as _;
use nl_shader as _;
use nl_sound as _;
use nl_surface as _;
use nl_system as _;

/// Runs at the start of the game's end-of-frame routine.
///
/// # Safety
/// `guest` must point to a valid `NlGuest` for the length of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_frame_tick(guest: *mut NlGuest) {
    let _ = guest;
    session::lock().frame_ended();
}

/// Runs when the game's GamePad read returns, before the game looks at what
/// it got.
///
/// # Safety
/// `guest` must point to a valid `NlGuest` for the length of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_vpad_hook(guest: *mut NlGuest) {
    session::lock().gamepad_read(unsafe { &mut *guest });
}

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

/// Runs when the game's Wii Remote read returns, before the game looks at
/// what it got.
///
/// # Safety
/// `guest` must point to a valid `NlGuest` for the length of the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_padscore_hook(guest: *mut NlGuest) {
    session::lock().remote_read(unsafe { &mut *guest });
}
