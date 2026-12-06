fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        // A render can outlive the JavaScript worker that loaded the addon.
        println!("cargo:rustc-cdylib-link-arg=-Wl,-z,nodelete");
    }
}
