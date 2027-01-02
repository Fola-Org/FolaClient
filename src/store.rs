//! Reading and writing the Fola Client config file through the mod config API.

use crate::model::{CONFIG_FILE, State};
use mod_api::serde_json::Value;
use mod_api::{ClientHost, ConfigPath};

fn config_path() -> Option<ConfigPath> {
    ConfigPath::new(CONFIG_FILE).ok()
}

fn read_config(host: &dyn ClientHost) -> Option<Value> {
    let path = config_path()?;
    let bytes = host.config_files().read(&path).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    mod_api::serde_json::from_str::<Value>(&text).ok()
}

/// Loads `config.json` into `st`. Missing or malformed files simply keep the defaults.
pub fn load(host: &dyn ClientHost, st: &mut State) -> bool {
    match read_config(host) {
        Some(v) => {
            st.apply_config(&v);
            true
        }
        None => false,
    }
}

/// Writes `config.json`. Returns whether the write succeeded.
pub fn save(host: &dyn ClientHost, st: &State) -> bool {
    let Some(path) = config_path() else {
        return false;
    };
    let text = st.to_config().to_string();
    host.config_files().write(&path, text.as_bytes()).is_ok()
}

/// Reads whether a module is enabled straight from the saved file. Used by startup hooks that run
/// before the first client tick, when the in-memory state has not been loaded yet.
pub fn peek_enabled(host: &dyn ClientHost, id: &str) -> bool {
    read_config(host)
        .and_then(|v| {
            v.get("modules")
                .and_then(|m| m.get(id))
                .and_then(|m| m.get("enabled"))
                .and_then(Value::as_bool)
        })
        .unwrap_or(false)
}

/// Reads an integer option of a module from the saved file (startup hooks only).
pub fn peek_opt(host: &dyn ClientHost, id: &str, key: &str, default: i32) -> i32 {
    read_config(host)
        .and_then(|v| {
            v.get("modules")
                .and_then(|m| m.get(id))
                .and_then(|m| m.get("opts"))
                .and_then(|m| m.get(key))
                .and_then(Value::as_i64)
        })
        .map(|n| n as i32)
        .unwrap_or(default)
}
