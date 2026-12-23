//! Runs a command of the compiled BoxLang core (bx/App.bxs, embedded as bytecode). There is no compiler in the app: it reads the
//! bytecode with MatchBox's own decoder (which rebuilds the classes the core shares) and calls `call( dir, command, json )`.
use anyhow::{anyhow, Result};
use matchbox_vm::{types::{BxValue, BxVM}, vm::VM, Chunk};
use std::collections::HashMap;

const APP_BXB: &[u8] = include_bytes!("../../bx/App.bxb");

/// Runs one core command and returns its envelope as JSON.
///
/// * `data_dir` - The app's data folder, the core's first argument.
/// * `command` - The command words, for example "version".
/// * `json` - The input as a JSON object, or "" for none.
pub fn call(data_dir: &str, command: &str, json: &str) -> Result<String> {
    let mut chunk: Chunk = matchbox_vm::types::shared::decode(APP_BXB).map_err(|e| anyhow!("bad bytecode: {e}"))?;
    chunk.reconstruct_functions();
    // The VM is not Send, so each call builds its own.
    let mut vm = VM::new_with_bifs(HashMap::new(), HashMap::new());
    vm.interpret(chunk)?;
    let f = vm.get_global("call").ok_or_else(|| anyhow!("the BoxLang core has no call function"))?;
    let args = [data_dir, command, json].iter().map(|s| BxValue::new_ptr(vm.string_new(s.to_string()))).collect();
    let out = vm.call_function_value(f, args, None)?;
    Ok(vm.to_string(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope(command: &str, json: &str) -> serde_json::Value {
        serde_json::from_str(&call("/tmp/try-bxos-test", command, json).unwrap()).unwrap()
    }

    #[test]
    fn version_answers_with_the_app_version() {
        let e = envelope("version", "");
        assert_eq!(e["ok"], true);
        assert_eq!(e["exit"], 0);
        assert_eq!(e["data"]["version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(e["version"], env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn an_unknown_command_is_a_usage_error() {
        let e = envelope("nope", "");
        assert_eq!(e["ok"], false);
        assert_eq!(e["exit"], 2);
        assert_eq!(e["error"], "Unknown command: nope");
    }

    #[test]
    fn settings_are_saved_and_read_back_in_the_data_folder() {
        let dir = std::env::temp_dir().join(format!("try-bxos-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let d = dir.to_str().unwrap();
        let e: serde_json::Value =
            serde_json::from_str(&call(d, "settings save", r#"{"cpus":2,"image":"/x.img"}"#).unwrap()).unwrap();
        assert_eq!(e["ok"], true, "{e}");
        assert!(dir.join("machine.json").exists());
        let e: serde_json::Value = serde_json::from_str(&call(d, "settings get", "").unwrap()).unwrap();
        assert_eq!(e["data"]["cpus"], 2);
        assert_eq!(e["data"]["image"], "/x.img");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_guest_hello_is_checked() {
        let e = envelope("status check", r#"{"v":1,"type":"hello","package":"1.0.1-1","protocols":{"status":[1]}}"#);
        assert_eq!(e["data"]["kind"], "hello");
        assert_eq!(e["data"]["status"], 1);
    }

    #[test]
    fn input_must_be_a_json_object() {
        assert_eq!(envelope("version", "{bad")["exit"], 2);
        assert_eq!(envelope("version", "[1]")["exit"], 2);
        assert_eq!(envelope("version", "{}")["exit"], 0);
    }
}
