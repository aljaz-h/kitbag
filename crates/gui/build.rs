// Windows only: icon, version information and an application manifest (long paths, sharp text
// on high-DPI screens, runs as the invoking user). The check uses the *target* OS, not the host.
fn main() {
    println!("cargo:rerun-if-changed=../../assets/kitbag.ico");
    println!("cargo:rerun-if-changed=../../assets/kitbag.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = std::fs::read_to_string("../../assets/kitbag.manifest").expect("manifest");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../../assets/kitbag.ico")
        .set_manifest(&manifest)
        .set("ProductName", "Kitbag")
        .set("FileDescription", "Kitbag - IT troubleshooting toolkit")
        .set("OriginalFilename", "kitbag.exe")
        .set("InternalName", "kitbag")
        .set("CompanyName", "aljaz-h")
        .set("LegalCopyright", "GPL-3.0-or-later. Source: https://github.com/aljaz-h/kitbag");
    if let Err(e) = res.compile() {
        // Never fail the build over cosmetics, but say so loudly.
        println!("cargo:warning=could not embed Windows resources: {e}");
    }
}
