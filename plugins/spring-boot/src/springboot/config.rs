//! Reading `application.properties` / `application*.yml` and resolving server settings.

use super::model::{ConfigData, EffectiveConfig};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const MAX_CONFIG_BYTES: u64 = 512 * 1024;

static CONFIG_FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(application|bootstrap)(?:-(.+))?\.(properties|ya?ml)$").unwrap()
});
static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\$\{([^{}]+)\}").unwrap());
static PROFILE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]*$").unwrap());

fn read_text(path: &Path) -> String {
    let Ok(file) = fs::File::open(path) else {
        return String::new();
    };
    let mut bytes = Vec::new();
    if file.take(MAX_CONFIG_BYTES).read_to_end(&mut bytes).is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub(super) fn is_valid_profile(name: &str) -> bool {
    PROFILE_NAME.is_match(name)
}

pub(super) fn lenient_profiles(values: &[String]) -> Vec<String> {
    let mut names = Vec::new();
    for value in values {
        for raw in value.split(',') {
            let name = raw.trim();
            if is_valid_profile(name) && !names.iter().any(|existing| existing == name) {
                names.push(name.to_owned());
                if names.len() >= 32 {
                    return names;
                }
            }
        }
    }
    names
}

pub fn parse_properties(text: &str) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    let mut logical: Vec<String> = Vec::new();
    let mut pending = String::new();
    for raw in text.lines() {
        let part = if pending.is_empty() {
            raw
        } else {
            raw.trim_start()
        };
        let line = format!("{pending}{part}");
        let trimmed = line.trim_end();
        let trailing = trimmed.chars().rev().take_while(|c| *c == '\\').count();
        if trailing % 2 == 1 {
            pending = trimmed[..trimmed.len() - 1].to_owned();
            continue;
        }
        pending.clear();
        logical.push(line);
    }
    if !pending.is_empty() {
        logical.push(pending);
    }
    for line in logical {
        let stripped = line.trim_start();
        if stripped.is_empty() || stripped.starts_with('#') || stripped.starts_with('!') {
            continue;
        }
        let chars: Vec<char> = stripped.chars().collect();
        let mut index = 0;
        let mut separator = None;
        while index < chars.len() {
            match chars[index] {
                '\\' => index += 2,
                '=' | ':' => {
                    separator = Some(index);
                    break;
                }
                _ => index += 1,
            }
        }
        let (key_part, value_part) = match separator {
            Some(at) => {
                let key: String = chars[..at].iter().collect();
                let value: String = chars[at + 1..].iter().collect();
                (key, value)
            }
            None => (stripped.to_owned(), String::new()),
        };
        let key = unescape_properties(key_part.trim());
        if !key.is_empty() {
            result.insert(key, unescape_properties(value_part.trim()));
        }
    }
    result
}

fn unescape_properties(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '\\' && index + 1 < chars.len() {
            let next = chars[index + 1];
            match next {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'u' if index + 5 < chars.len() => {
                    let hex: String = chars[index + 2..index + 6].iter().collect();
                    match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        Some(decoded) => {
                            out.push(decoded);
                            index += 6;
                            continue;
                        }
                        None => out.push(next),
                    }
                }
                _ => out.push(next),
            }
            index += 2;
            continue;
        }
        out.push(ch);
        index += 1;
    }
    out
}

pub fn parse_yaml_flat(text: &str) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    let mut stack: Vec<(usize, String)> = Vec::new();
    for raw in text.lines() {
        if raw.trim().is_empty() {
            continue;
        }
        let stripped = raw.trim_start_matches(' ');
        if stripped.starts_with('#') || stripped == "---" || stripped == "..." {
            continue;
        }
        let indent = raw.len() - stripped.len();
        if raw[..indent].contains('\t') || stripped.starts_with("- ") {
            continue;
        }
        let line = strip_yaml_comment(stripped);
        let Some((key_part, rest)) = line.split_once(':') else {
            continue;
        };
        let mut key = key_part.trim();
        if key.len() >= 2 {
            let first = key.chars().next().unwrap();
            let last = key.chars().last().unwrap();
            if first == last && (first == '"' || first == '\'') {
                key = &key[1..key.len() - 1];
            }
        }
        if key.is_empty() {
            continue;
        }
        while stack.last().is_some_and(|(top, _)| *top >= indent) {
            stack.pop();
        }
        let rest = rest.trim();
        if rest.is_empty() || matches!(rest, "|" | ">" | "|-" | ">-" | "|+" | ">+") {
            stack.push((indent, key.to_owned()));
            continue;
        }
        let full = stack
            .iter()
            .map(|(_, name)| name.as_str())
            .chain(std::iter::once(key))
            .collect::<Vec<_>>()
            .join(".");
        result.insert(full, yaml_scalar(rest));
    }
    result
}

fn strip_yaml_comment(text: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut previous: Option<char> = None;
    let mut chars = text.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if let Some(active) = quote {
            if ch == '\\' && active == '"' {
                chars.next();
            } else if ch == active {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == '#' && previous.is_none_or(|c| c.is_whitespace()) {
            return text[..index].trim_end();
        }
        previous = Some(ch);
    }
    text.trim_end()
}

fn yaml_scalar(text: &str) -> String {
    let text = text.trim();
    let chars: Vec<char> = text.chars().collect();
    if chars.len() >= 2
        && chars[0] == chars[chars.len() - 1]
        && (chars[0] == '"' || chars[0] == '\'')
    {
        let inner: String = chars[1..chars.len() - 1].iter().collect();
        return if chars[0] == '"' {
            inner.replace("\\\"", "\"").replace("\\\\", "\\")
        } else {
            inner
        };
    }
    text.to_owned()
}

fn config_dirs(app_dir: &Path) -> [PathBuf; 3] {
    [
        app_dir.join("src/main/resources"),
        app_dir.join("src/main/resources/config"),
        app_dir.join("config"),
    ]
}

pub fn read_config(app_dir: &Path) -> ConfigData {
    let mut data = ConfigData::default();
    let mut profile_names: BTreeSet<String> = BTreeSet::new();
    for directory in config_dirs(app_dir) {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
            .filter(|name| CONFIG_FILE.is_match(name))
            .collect();
        // Properties win over YAML in the same directory (stable sort keeps names alphabetical).
        names.sort();
        names.sort_by_key(|name| name.ends_with(".properties"));
        for name in names {
            let path = directory.join(&name);
            let Some(captures) = CONFIG_FILE.captures(&name) else {
                continue;
            };
            let parsed = if name.ends_with(".properties") {
                parse_properties(&read_text(&path))
            } else {
                parse_yaml_flat(&read_text(&path))
            };
            if parsed.is_empty() {
                continue;
            }
            if let Ok(relative) = path.strip_prefix(app_dir) {
                data.files
                    .push(relative.to_string_lossy().replace('\\', "/"));
            }
            match captures.get(2) {
                Some(profile_part) => {
                    for profile in profile_part.as_str().split(',') {
                        let profile = profile.trim();
                        if profile.is_empty() {
                            continue;
                        }
                        profile_names.insert(profile.to_owned());
                        data.profiles
                            .entry(profile.to_owned())
                            .or_default()
                            .extend(parsed.clone());
                    }
                }
                None => data.base.extend(parsed),
            }
        }
    }
    let mut declared = Vec::new();
    for key in ["spring.profiles.active", "spring.profiles.include"] {
        if let Some(value) = data.base.get(key)
            && !value.contains("${")
        {
            for profile in value.split(',') {
                let profile = profile.trim();
                if is_valid_profile(profile) {
                    declared.push(profile.to_owned());
                }
            }
        }
    }
    profile_names.extend(declared);
    data.files.sort();
    data.files.dedup();
    data.profile_names = profile_names.into_iter().collect();
    data
}

fn resolve_placeholders(value: &str, merged: &BTreeMap<String, String>, depth: usize) -> String {
    if !value.contains("${") || depth > 5 {
        return value.to_owned();
    }
    PLACEHOLDER
        .replace_all(value, |captures: &regex::Captures| {
            let token = &captures[1];
            let (key, default) = token.split_once(':').unwrap_or((token, ""));
            let found = merged.get(key).map(String::as_str).unwrap_or(default);
            if found == value {
                captures[0].to_owned()
            } else {
                resolve_placeholders(found, merged, depth + 1)
            }
        })
        .into_owned()
}

pub fn effective_config(
    config: &ConfigData,
    profiles: &[String],
    args: &[String],
) -> EffectiveConfig {
    let mut cli: BTreeMap<String, String> = BTreeMap::new();
    for token in args {
        if let Some(body) = token.strip_prefix("--") {
            let (key, value) = body.split_once('=').unwrap_or((body, "true"));
            cli.insert(key.to_owned(), value.to_owned());
        }
    }
    let mut selected = lenient_profiles(profiles);
    if selected.is_empty()
        && let Some(active) = config.base.get("spring.profiles.active")
    {
        let resolved = resolve_placeholders(active, &config.base, 0);
        selected = lenient_profiles(&[resolved]);
    }
    let mut merged = config.base.clone();
    for profile in &selected {
        if let Some(values) = config.profiles.get(profile) {
            merged.extend(values.clone());
        }
    }
    merged.extend(cli);
    let lookup = |key: &str, default: &str| -> String {
        let value = merged.get(key).map(String::as_str).unwrap_or(default);
        resolve_placeholders(value, &merged, 0)
    };
    let parse_port = |raw: &str| -> Option<u16> {
        let raw = raw.trim();
        if raw.is_empty() || raw.contains("${") {
            return None;
        }
        raw.parse::<u16>().ok().filter(|port| *port > 0)
    };
    let app_port = if merged.contains_key("server.port") {
        parse_port(&lookup("server.port", ""))
    } else {
        Some(8080)
    };
    let management_raw = lookup("management.server.port", "");
    let management_port = if management_raw.trim() == "-1" {
        None
    } else if management_raw.trim().is_empty() {
        app_port
    } else {
        parse_port(&management_raw)
    };
    let context = {
        let raw = lookup("server.servlet.context-path", "");
        if raw.trim().is_empty() {
            lookup("server.context-path", "")
        } else {
            raw
        }
    };
    let context_path = normalize_path(&context, false);
    let actuator_base_path = if merged.contains_key("management.endpoints.web.base-path") {
        normalize_path(&lookup("management.endpoints.web.base-path", ""), true)
    } else {
        "/actuator".to_owned()
    };
    let management_base = normalize_path(&lookup("management.server.base-path", ""), false);
    let app_url = app_port.map(|port| format!("http://localhost:{port}{context_path}"));
    let actuator_url = match management_port {
        Some(port) if !actuator_base_path.is_empty() => Some(format!(
            "http://127.0.0.1:{port}{management_base}{actuator_base_path}"
        )),
        _ => None,
    };
    EffectiveConfig {
        profiles: selected,
        app_port,
        management_port,
        context_path,
        actuator_base_path,
        app_url,
        actuator_url,
        spring_app_name: lookup("spring.application.name", ""),
    }
}

fn normalize_path(raw: &str, root_on_empty: bool) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return if root_on_empty {
            "/".to_owned()
        } else {
            String::new()
        };
    }
    let mut path = if raw.starts_with('/') {
        raw.to_owned()
    } else {
        format!("/{raw}")
    };
    while path.len() > 1 && path.ends_with('/') {
        path.pop();
    }
    path
}
