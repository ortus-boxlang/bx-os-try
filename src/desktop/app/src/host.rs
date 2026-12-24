//! What the app knows about the host: the input of the core's `launch plan` (see bx/bxtryapp/models/HostInfo.bx). Values the guest
//! would refuse are left out by the core, so this only gathers.
use serde_json::{json, Value};
use std::path::Path;

/// Gathers the host input.
///
/// * `resources` - The app's resource folder; the QEMU runtime is its `qemu` folder on Windows and macOS.
pub fn info(resources: &Path) -> Value {
    let system = match std::env::consts::OS {
        "macos" => "macos",
        "windows" => "windows",
        _ => "linux",
    };
    let mut path: Vec<String> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).map(|d| d.to_string_lossy().to_string()).collect())
        .unwrap_or_default();
    for d in ["/usr/local/bin", "/usr/bin"] {
        if !path.iter().any(|p| p == d) {
            path.push(d.to_string());
        }
    }
    let mut out = json!({
        "system": system,
        "arch": std::env::consts::ARCH,
        "version": version(),
        "locale": locale(),
        "timezone": timezone(),
        "appVersion": env!("CARGO_PKG_VERSION"),
        "path": path,
        "hypervisor": hypervisor(),
        "qemuDir": resources.join("qemu").to_string_lossy(),
    });
    if system == "windows" {
        let [qmp, status] = free_ports();
        out["ports"] = json!({ "qmp": qmp, "status": status });
    }
    out
}

/// Whether QEMU can use the host's hypervisor. Linux: this user can open /dev/kvm.
#[cfg(target_os = "linux")]
pub fn hypervisor() -> bool {
    std::fs::OpenOptions::new().read(true).write(true).open("/dev/kvm").is_ok()
}

/// Whether QEMU can use the host's hypervisor. macOS: the Hypervisor framework is supported (kern.hv_support is 1; 0 on Intel Macs
/// without it and inside most virtual machines, such as CI runners).
#[cfg(target_os = "macos")]
pub fn hypervisor() -> bool {
    run("sysctl", &["-n", "kern.hv_support"]) == "1"
}

/// Whether QEMU can use the host's hypervisor. Windows: the Windows Hypervisor Platform answers that a hypervisor is present.
/// WinHvPlatform.dll exists only when that feature is on, so it is loaded at run time from System32 (linking it would stop the app
/// from starting at all on a PC without it).
#[cfg(windows)]
pub fn hypervisor() -> bool {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }
    /// WHvGetCapability(code, buffer, size, written) -> HRESULT.
    type GetCapability = unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32;
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
    const HYPERVISOR_PRESENT: u32 = 0; // WHvCapabilityCodeHypervisorPresent
    let name: Vec<u16> = "WinHvPlatform.dll".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let module = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if module.is_null() {
            return false;
        }
        let address = GetProcAddress(module, c"WHvGetCapability".as_ptr().cast());
        if address.is_null() {
            return false;
        }
        let get: GetCapability = std::mem::transmute(address);
        // WHV_CAPABILITY is a union; for this code it holds a BOOL at the start. 64 aligned bytes are more than any member needs.
        let mut buffer = [0u64; 8];
        let mut written = 0u32;
        let result = get(HYPERVISOR_PRESENT, buffer.as_mut_ptr().cast(), 64, &mut written);
        result >= 0 && written >= 4 && (buffer[0] & 0xffff_ffff) != 0
    }
}

/// The system's name and version, for example "Ubuntu 24.04.1 LTS" or "15.2".
fn version() -> String {
    if cfg!(target_os = "macos") {
        return run("sw_vers", &["-productVersion"]);
    }
    let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    for key in ["PRETTY_NAME=", "NAME="] {
        if let Some(l) = text.lines().find(|l| l.starts_with(key)) {
            return l[key.len()..].trim_matches('"').to_string();
        }
    }
    String::new()
}

/// The locale, for example en_US.UTF-8.
fn locale() -> String {
    for key in ["LC_ALL", "LANG"] {
        if let Ok(v) = std::env::var(key) {
            if !v.is_empty() && v != "C" && v != "POSIX" {
                return v.replace(".utf8", ".UTF-8");
            }
        }
    }
    if cfg!(target_os = "macos") {
        let l = run("defaults", &["read", "-g", "AppleLocale"]);
        if !l.is_empty() {
            return format!("{}.UTF-8", l.split('@').next().unwrap_or_default());
        }
    }
    String::new()
}

/// The time zone, for example America/Chicago: TZ, or where /etc/localtime points.
fn timezone() -> String {
    if let Ok(tz) = std::env::var("TZ") {
        if tz.contains('/') || tz == "UTC" {
            return tz.trim_start_matches(':').to_string();
        }
    }
    std::fs::read_link("/etc/localtime")
        .ok()
        .and_then(|p| p.to_string_lossy().split("zoneinfo/").nth(1).map(str::to_string))
        .unwrap_or_default()
}

/// Two different loopback TCP ports nobody is using now (Windows talks to QEMU over loopback TCP). Both listeners are held until
/// both ports are known, so the system cannot hand out the same port twice.
pub(crate) fn free_ports() -> [u16; 2] {
    let bind = || std::net::TcpListener::bind("127.0.0.1:0").ok();
    let (first, second) = (bind(), bind());
    let port = |l: &Option<std::net::TcpListener>| l.as_ref().and_then(|l| l.local_addr().ok()).map(|a| a.port()).unwrap_or(0);
    [port(&first), port(&second)]
}

/// The trimmed output of a command, or "" when it fails.
fn run(program: &str, args: &[&str]) -> String {
    std::process::Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_input_passes_the_core() {
        let host = info(Path::new("/opt/try-bxos"));
        assert!(["linux", "macos", "windows"].contains(&host["system"].as_str().unwrap()));
        let e: Value = serde_json::from_str(&crate::bx::call("/tmp/tbx-host", "host line", &host.to_string()).unwrap()).unwrap();
        assert_eq!(e["ok"], true, "{e}");
        assert!(e["data"]["line"].as_str().unwrap().starts_with(&format!("host={}", host["system"].as_str().unwrap())));
    }

    #[test]
    fn the_host_check_matches_the_hypervisor() {
        let host = info(Path::new("/opt/try-bxos"));
        assert_eq!(host["hypervisor"].as_bool(), Some(hypervisor()));
        let e: Value = serde_json::from_str(&crate::bx::call("/tmp/tbx-host", "host check", &host.to_string()).unwrap()).unwrap();
        assert_eq!(e["ok"], true, "{e}");
        assert_eq!(e["data"]["hypervisor"], host["hypervisor"]);
        assert_eq!(e["data"]["fix"] == "", hypervisor(), "{e}");
    }
}
