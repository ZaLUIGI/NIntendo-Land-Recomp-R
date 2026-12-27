//! What the C++ side calls.

use crate::layout::{self, NlLayoutError, NlSurfaceLayout};
use crate::surface::NlSurfaceShape;

unsafe fn answer<T, E>(result: Result<T, E>, value: *mut T, error: *mut E) -> bool {
    match result {
        Ok(found) => unsafe { value.write(found) },
        Err(why) => {
            unsafe { error.write(why) };
            return false;
        }
    }
    true
}

/// Works out a new surface as GX2CalcSurfaceSizeAndAlignment does.
///
/// # Safety
/// `shape` must be readable, `layout` and `error` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_surface_layout(
    shape: *const NlSurfaceShape,
    layout: *mut NlSurfaceLayout,
    error: *mut NlLayoutError,
) -> bool {
    unsafe { answer(layout::new_surface(&*shape), layout, error) }
}
