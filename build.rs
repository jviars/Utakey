//! Windows executables carry the logo in their resources so Explorer,
//! the taskbar and the installer show it. On every other target this
//! script does nothing at all.

use std::env;
use std::fs;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=assets/branding/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = env::var("CARGO_MANIFEST_DIR").expect("manifest dir");
    let ico = Path::new(&manifest).join("assets").join("branding").join("icon.ico");
    let out = env::var("OUT_DIR").expect("out dir");
    let rc = Path::new(&out).join("icon.rc");
    // windres is happiest with forward slashes even for windows paths
    let ico_path = ico.display().to_string().replace('\\', "/");
    fs::write(&rc, format!("1 ICON \"{}\"\n", ico_path)).expect("write rc");
    let _ = embed_resource::compile(&rc, embed_resource::NONE);
}
