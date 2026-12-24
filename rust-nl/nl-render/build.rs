//! Keeps include/nl_render.h in step with the exported functions.

fn main() {
    let crate_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=cbindgen.toml");
    let config = cbindgen::Config::from_root_or_default(&crate_dir);
    // Only these two files face C++; the SDL declarations stay out of it.
    cbindgen::Builder::new()
        .with_config(config)
        .with_src(format!("{crate_dir}/src/api.rs"))
        .with_src(format!("{crate_dir}/src/ffi.rs"))
        .generate()
        .expect("cbindgen could not read the crate")
        .write_to_file(format!("{crate_dir}/include/nl_render.h"));
}
