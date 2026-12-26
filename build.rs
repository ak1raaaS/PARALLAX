fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/icon.res");
        println!("cargo:rustc-link-arg-bin=parallax=assets/icon.res");
    }
}
