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
        "kvm": system == "linux" && std::fs::OpenOptions::new().read(true).write(true).open("/dev/kvm").is_ok(),
        "qemuDir": resources.join("qemu").to_string_lossy(),
    });
    if system == "windows" {
        let [qmp, status] = free_ports();
        out["ports"] = json!({ "qmp": qmp, "status": status });
    }
    out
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
}
