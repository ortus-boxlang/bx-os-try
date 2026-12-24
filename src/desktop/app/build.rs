fn main() {
    // The app embeds the compiled BoxLang core. Build it first with: npm run bx:build.
    let bxb = std::path::Path::new("../bx/App.bxb");
    println!("cargo:rerun-if-changed=../bx/App.bxb");
    if !bxb.exists() {
        panic!("bx/App.bxb is missing. Run npm run bx:build (needs the matchbox command line) before building.");
    }
    // Windows and macOS bundle the QEMU runtime as the qemu resource folder (tauri.windows.conf.json, tauri.macos.conf.json);
    // scripts/fetch-runtime.sh puts it there and writes qemu/.version. Linux uses the system QEMU.
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    println!("cargo:rerun-if-changed=qemu/.version");
    if (os == "windows" || os == "macos") && !std::path::Path::new("qemu/.version").exists() {
        panic!("app/qemu is missing: the {os} app bundles the QEMU runtime. Run scripts/fetch-runtime.sh from the repository first.");
    }
    tauri_build::build()
}
