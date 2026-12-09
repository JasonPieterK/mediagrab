fn main() {
    slint_build::compile("ui/main.slint").expect("slint build failed");
    // The build script runs on the host, so read the target from Cargo.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icon.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icon not embedded in the exe: {e}");
        }
    }
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
}
