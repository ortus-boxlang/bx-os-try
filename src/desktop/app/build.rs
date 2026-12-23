fn main() {
    // The app embeds the compiled BoxLang core. Build it first with: npm run bx:build.
    let bxb = std::path::Path::new("../bx/App.bxb");
    println!("cargo:rerun-if-changed=../bx/App.bxb");
    if !bxb.exists() {
        panic!("bx/App.bxb is missing. Run npm run bx:build (needs the matchbox command line) before building.");
    }
    tauri_build::build()
}
