//! Keeps include/nl_recompiler.h in step with the exported functions.

fn main() {
    let crate_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=cbindgen.toml");
    cbindgen::generate(&crate_dir)
        .expect("cbindgen could not read the crate")
        .write_to_file(format!("{crate_dir}/include/nl_recompiler.h"));
}
