#[test]
fn reports_the_crate_version() {
    assert_eq!(rentnerpdf::engine_version(), env!("CARGO_PKG_VERSION"));
}
