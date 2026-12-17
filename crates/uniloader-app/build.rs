// Windows resources for uniloader.exe: the icon (Explorer, shortcuts,
// taskbar before the window sets its own), version details (publisher,
// product name, copyright, shown in Properties and used by antivirus
// reputation), and an application manifest.
fn main() {
    println!("cargo:rerun-if-changed=assets/logo/uniloader.ico");
    println!("cargo:rerun-if-changed=assets/uniloader.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/logo/uniloader.ico");
        res.set("ProductName", "UniLoader");
        res.set("FileDescription", "UniLoader");
        res.set("CompanyName", "PoatanP");
        res.set("LegalCopyright", "Copyright (c) 2026 PoatanP. MIT License.");
        res.set("OriginalFilename", "UniLoader.exe");
        res.set("InternalName", "UniLoader");
        res.set("Comments", "Minecraft mod and modpack manager. https://github.com/PoatanP/UniLoader");
        res.set_manifest_file("assets/uniloader.manifest");
        if let Err(e) = res.compile() {
            println!("cargo:warning=couldn't embed Windows resources: {e}");
        }
    }
}
