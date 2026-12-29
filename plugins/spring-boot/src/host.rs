//! Thin helpers over the Winc plugin host protocol.
//!
//! Every function takes a `Host` so callers stay independent from JSON-RPC details.

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;
use url::Url;
use winc_plugin::{Cancel, Host, RpcError};

pub fn clip(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

fn error_text(host: &Host, error: &RpcError) -> String {
    error.to_value(host.messages())["message"]
        .as_str()
        .unwrap_or("request failed")
        .to_owned()
}

/// Make a request to Winc and wait for its reply.
pub fn call(host: &Host, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
    host.request(method, params, timeout, &Cancel::default())
        .map_err(|error| error_text(host, &error))
}

pub fn notify(host: &Host, message: &str, error: bool) {
    let message = clip(message.trim(), 500);
    if message.is_empty() {
        return;
    }
    let mut params = json!({ "message": message });
    if error {
        params["level"] = Value::String("error".to_owned());
    }
    host.notify("winc/notify", params);
}

pub fn info(host: &Host, message: &str) {
    notify(host, message, false);
}

pub fn error(host: &Host, message: &str) {
    notify(host, message, true);
}

/// Open an HTTP(S) URL in the system browser.
pub fn open_url(host: &Host, url: &str) -> Result<(), String> {
    let url = url.trim();
    if url.len() > 2048 || url.chars().any(char::is_control) {
        return Err("URL is too long or contains control characters".to_owned());
    }
    let parsed = Url::parse(url).map_err(|_| "URL is invalid".to_owned())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("only http and https URLs can be opened".to_owned());
    }
    host.notify("winc/openUrl", json!({ "url": url }));
    Ok(())
}

/// Opens a `.springrun` descriptor so Winc displays this plugin's file-backed page
/// in the editor area (`view` intentionally omitted so `Opens::text` stays false).
pub fn open_config_tab_file(host: &Host, path: &Path) {
    let path = path.to_string_lossy();
    if !path.is_empty() && path.len() <= 4000 {
        host.notify("winc/openFile", json!({ "path": path }));
    }
}

pub fn set_page_title(host: &Host, page: &str, tab: u64, title: &str) {
    host.notify(
        "winc/setTitle",
        json!({ "page": page, "tab": tab, "title": crate::ui::clip(title, 120) }),
    );
}

/// Open a file in the Winc editor, optionally moving to a 1-based line.
pub fn open_file(host: &Host, path: &Path, line: Option<usize>) {
    let path = path.to_string_lossy();
    if path.is_empty() || path.len() > 4000 {
        return;
    }
    let mut params = json!({ "path": path, "view": "text" });
    if let Some(line) = line.filter(|line| *line > 0) {
        params["line"] = json!(line);
    }
    host.notify("winc/openFile", params);
}

pub fn open_folder(host: &Host, path: &Path, new_window: bool) -> Result<(), String> {
    call(
        host,
        "winc/openFolder",
        json!({ "path": path.to_string_lossy(), "newWindow": new_window }),
        Duration::from_secs(30),
    )
    .map(|_| ())
}

/// Read a secret setting declared as `secret` in the manifest.
pub fn get_secret(host: &Host, key: &str) -> Option<String> {
    call(
        host,
        "winc/getSecret",
        json!({ "key": key }),
        Duration::from_secs(3),
    )
    .ok()
    .and_then(|reply| {
        reply
            .get("value")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    })
}

/// Ask Winc to report changes of files matching the given name patterns.
pub fn watch_files(host: &Host, patterns: &[&str]) -> Result<(), String> {
    let patterns: Vec<Value> = patterns
        .iter()
        .map(|pattern| Value::String((*pattern).to_owned()))
        .collect();
    call(
        host,
        "winc/watchFiles",
        json!({ "patterns": patterns }),
        Duration::from_secs(5),
    )
    .map(|_| ())
}

/// Show a quick-pick list and return the selected index.
pub fn show_pick(host: &Host, title: &str, items: &[(String, String)]) -> Option<usize> {
    if items.is_empty() {
        return None;
    }
    let entries: Vec<Value> = items
        .iter()
        .map(|(label, detail)| json!({ "label": label, "detail": detail }))
        .collect();
    let reply = call(
        host,
        "winc/showPick",
        json!({ "title": title, "items": entries }),
        Duration::from_secs(3600),
    )
    .ok()?;
    reply
        .get("index")
        .and_then(Value::as_u64)
        .map(|index| index as usize)
}

/// Start a program in a Winc terminal panel. Returns Winc's terminal id.
pub fn open_terminal(
    host: &Host,
    argv: &[String],
    cwd: &Path,
    env: &BTreeMap<String, String>,
    title: &str,
    show: bool,
    save_all: bool,
) -> Result<u64, String> {
    if argv.is_empty() {
        return Err("empty command".to_owned());
    }
    let params = json!({
        "argv": argv,
        "cwd": { "path": cwd.to_string_lossy() },
        "env": env,
        "title": title,
        "show": show,
        "save": if save_all { "all" } else { "none" },
    });
    let reply = call(host, "winc/openTerminal", params, Duration::from_secs(15))?;
    reply
        .get("id")
        .and_then(Value::as_u64)
        .ok_or_else(|| "Winc did not return a terminal id".to_owned())
}

/// Bring an existing plugin terminal tab to the front.
pub fn show_terminal(host: &Host, terminal_id: u64) -> Result<(), String> {
    call(
        host,
        "winc/showTerminal",
        json!({ "id": terminal_id }),
        Duration::from_secs(5),
    )
    .map(|_| ())
}

pub fn kill_terminal(host: &Host, terminal_id: u64) -> Result<(), String> {
    call(
        host,
        "winc/killTerminal",
        json!({ "id": terminal_id }),
        Duration::from_secs(5),
    )
    .map(|_| ())
}

/// Read the tail of a plugin-owned terminal. Winc answers immediately with its buffer.
pub fn terminal_output(host: &Host, terminal_id: u64, limit: usize) -> Result<Value, String> {
    call(
        host,
        "winc/terminalOutput",
        json!({ "id": terminal_id, "limit": limit }),
        Duration::from_secs(5),
    )
}
