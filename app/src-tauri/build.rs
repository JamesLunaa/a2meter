fn main() {
    // Npcap's wpcap.dll lives in System32\Npcap; it is delay-loaded and found via
    // a2capture::npcap::prepare() (called by the capture thread) before first use.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:wpcap.dll");
        println!("cargo:rustc-link-lib=delayimp");
    }
    tauri_build::build();
}
