//! Keeps include/nl_shader.h in step with the exported functions, and tells
//! cargo where shaderc is.

use std::path::PathBuf;

fn main() {
    let crate_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=cbindgen.toml");
    cbindgen::generate(&crate_dir)
        .expect("cbindgen could not read the crate")
        .write_to_file(format!("{crate_dir}/include/nl_shader.h"));
    link_shaderc();
}

/// Without either variable the library is looked for where the system keeps it.
fn link_shaderc() {
    println!("cargo:rerun-if-env-changed=NWIIU_SHADERC_LIB_DIR");
    println!("cargo:rerun-if-env-changed=VULKAN_SDK");
    let sdk = || {
        let windows = std::env::var("CARGO_CFG_WINDOWS").is_ok();
        let folder = if windows { "Lib" } else { "lib" };
        std::env::var_os("VULKAN_SDK").map(|sdk| PathBuf::from(sdk).join(folder))
    };
    let folder = std::env::var_os("NWIIU_SHADERC_LIB_DIR")
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from);
    if let Some(folder) = folder.or_else(sdk) {
        println!("cargo:rustc-link-search=native={}", folder.display());
    }
    println!("cargo:rustc-link-lib=dylib=shaderc_shared");
}
