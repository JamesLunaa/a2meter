//! Delay-load Npcap's wpcap.dll on Windows: it lives in System32\Npcap, which the binary adds
//! to the DLL search path at startup (a2capture::npcap::prepare) before the first pcap call.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:wpcap.dll");
        println!("cargo:rustc-link-lib=delayimp");
    }
}
