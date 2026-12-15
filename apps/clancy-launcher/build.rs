//! The launcher's icon (`assets/clancy.ico`, the brand kit's) in its executable, for Explorer,
//! shortcuts and the taskbar: `assets/clancy-icon.res`, a resource file made from the icon's
//! images (a test, `iconres`, checks it is the icon's), handed to the linker, which takes `.res`
//! files as they are. Kept made rather than made here, so that this script only names a file.

fn main() {
    println!("cargo:rerun-if-changed=assets/clancy-icon.res");
    let windows_msvc = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if windows_msvc {
        let dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
        println!("cargo:rustc-link-arg-bins={dir}\\assets\\clancy-icon.res");
    }
}
