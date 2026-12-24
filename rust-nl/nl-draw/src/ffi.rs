//! What the C++ side calls.

use crate::drawer::Drawer;
use crate::fixed::image;
use crate::state::{NlDrawState, NlStageShader};
use crate::textures::View;
use nl_guest::{NlConsole, NlText};
use nl_render::Renderer;
use nl_render::api::NlImage;
use nl_surface::NlSurface;
use std::ffi::c_void;

/// What a draw works with. `note` hears of everything that was left out.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NlDrawHost {
    pub drawer: *mut Drawer,
    pub renderer: *mut Renderer,
    pub console: *const NlConsole,
    pub context: *mut c_void,
    pub note: unsafe extern "C" fn(*mut c_void, NlText),
}

impl NlDrawHost {
    unsafe fn tell(&self, reason: &str) {
        unsafe { (self.note)(self.context, reason.into()) };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn nl_drawer_create() -> *mut Drawer {
    Box::into_raw(Box::default())
}

/// # Safety
/// `drawer` must come from nl_drawer_create and not be used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_drawer_destroy(drawer: *mut Drawer) {
    if !drawer.is_null() {
        drop(unsafe { Box::from_raw(drawer) });
    }
}

/// Returns whether anything was drawn. `pixel` is null for a draw that has no
/// pixel shader.
///
/// # Safety
/// Everything in `host` must be valid, and the other pointers as the fields
/// of what they point to say.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_drawer_draw(
    host: *const NlDrawHost,
    state: *const NlDrawState,
    vertex: *const NlStageShader,
    pixel: *const NlStageShader,
) -> bool {
    unsafe {
        let host = &*host;
        let drawn = (*host.drawer).draw(
            &mut *host.renderer,
            &*host.console,
            &*state,
            (&*vertex, pixel.as_ref()),
            &mut |reason| host.tell(reason),
        );
        drawn.unwrap_or_else(|why| {
            host.tell(&why);
            false
        })
    }
}

/// The texture that shows one level and slice of a surface, whether it was
/// drawn or filled by the game. Zero when there is none.
///
/// # Safety
/// Everything in `host` must be valid and `surface` readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_drawer_texture(
    host: *const NlDrawHost,
    surface: *const NlSurface,
    mip: u32,
    slice: u32,
) -> u64 {
    unsafe {
        let host = &*host;
        let view = View::of_target(*surface, mip, slice);
        (*host.drawer).texture(&mut *host.renderer, &*host.console, &view, &mut |reason| {
            host.tell(reason)
        })
    }
}

/// One level and slice of a surface as a target of the renderer.
///
/// # Safety
/// `surface` must be readable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_surface_image(
    surface: *const NlSurface,
    mip: u32,
    slice: u32,
) -> NlImage {
    image(unsafe { &*surface }, mip, slice)
}
