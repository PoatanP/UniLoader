// Give uniloader.exe its icon (Explorer, shortcuts, taskbar before the
// window sets its own).
fn main() {
    println!("cargo:rerun-if-changed=assets/logo/uniloader.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/logo/uniloader.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=couldn't embed the app icon: {e}");
        }
    }
}
