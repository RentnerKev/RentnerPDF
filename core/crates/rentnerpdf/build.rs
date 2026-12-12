//! Build-time data: the hyphenation tries, compiled from the TeX pattern
//! files in `assets/hyphenation` into `OUT_DIR` (see `build/hyphenation.rs`
//! for the format). Deterministic, no network, no other inputs.

#[path = "build/hyphenation.rs"]
mod hyphenation;

use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by Cargo"));
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("set by Cargo"));
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=build/hyphenation.rs");
    hyphenation::generate(&manifest.join("../../assets/hyphenation"), &out);
}
