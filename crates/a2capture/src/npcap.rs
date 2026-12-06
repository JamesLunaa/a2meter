//! Npcap's `wpcap.dll` lives in `System32\Npcap`, which isn't on the DLL search path unless
//! Npcap was installed in WinPcap-compatible mode. The binary delay-loads `wpcap.dll`
//! (see crates/a2cli/build.rs); [`prepare`] must run before the first capture call.

/// Checks Npcap is installed and lets the delay-loaded `wpcap.dll` be found.
#[cfg(windows)]
pub fn prepare() -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::System::LibraryLoader::SetDllDirectoryW;

    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let dir = std::path::Path::new(&root).join("System32").join("Npcap");
    if !dir.join("wpcap.dll").exists() {
        return Err(format!(
            "Npcap is not installed (no {}).\nInstall it from https://npcap.com (default options), then run this again.",
            dir.join("wpcap.dll").display()
        ));
    }
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 path that outlives the call.
    if unsafe { SetDllDirectoryW(wide.as_ptr()) } == 0 {
        return Err(format!(
            "couldn't add {} to the DLL search path",
            dir.display()
        ));
    }
    Ok(())
}

/// Elsewhere libpcap is a normal system library.
#[cfg(not(windows))]
pub fn prepare() -> Result<(), String> {
    Ok(())
}
