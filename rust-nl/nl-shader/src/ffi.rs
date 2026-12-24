//! What the C++ side calls.

use crate::fetch::{NlVertexInput, parse_fetch_shader};
use nl_guest::NlReason;

/// Reads the attributes of a fetch shader and returns how many there are, or
/// zero with the reason.
///
/// # Safety
/// `program` must have `length` readable bytes, `inputs` room for `capacity`
/// attributes and `reason` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nl_fetch_shader_inputs(
    program: *const u8,
    length: usize,
    inputs: *mut NlVertexInput,
    capacity: usize,
    reason: *mut NlReason,
) -> usize {
    let program = match length {
        0 => &[],
        _ => unsafe { std::slice::from_raw_parts(program, length) },
    };
    let found = parse_fetch_shader(program, [0; 2]).and_then(|found| {
        let fits = found.len() <= capacity;
        fits.then_some(found)
            .ok_or_else(|| "too many vertex attributes".into())
    });
    match found {
        Ok(found) => {
            unsafe { std::ptr::copy_nonoverlapping(found.as_ptr(), inputs, found.len()) };
            found.len()
        }
        Err(why) => {
            unsafe { reason.write(why.as_str().into()) };
            0
        }
    }
}
