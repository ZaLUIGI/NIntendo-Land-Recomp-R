//! `nn_uds` on a console without local wireless: calls report offline/no-op.

use nl_guest::{Call, Module};

pub fn library() -> Module<()> {
    Module::new("nn_uds", CALLS)
}

static CALLS: &[Call<()>] = &[Call::answers_zero("__sti___11_uds_Api_cpp_f5d9abb2")];
