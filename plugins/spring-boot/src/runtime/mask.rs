//! Hiding secrets before Actuator values are shown or stored.
//!
//! The rules follow Spring Boot's Sanitizer and are widened: the last word of the
//! last key segment names a secret. Adapted from the Spring Runtime plugin of
//! arnaud-ritti/openidea-plugins (MIT).

use serde_json::Value;

pub const MASK: &str = "******";

const ENDINGS: [&str; 6] = [
    "password",
    "passwd",
    "secret",
    "token",
    "credentials",
    "credential",
];
const KEYS: [&str; 8] = [
    "key",
    "apikey",
    "accesskey",
    "secretkey",
    "privatekey",
    "signingkey",
    "encryptionkey",
    "masterkey",
];

pub fn sensitive_key(key: &str) -> bool {
    let segment = key.rsplit('.').next().unwrap_or(key);
    let segment = segment.split('[').next().unwrap_or(segment);
    let chars: Vec<char> = segment.chars().collect();
    let mut last_word = String::new();
    for (index, &c) in chars.iter().enumerate() {
        if matches!(c, '-' | '_') {
            last_word.clear();
            continue;
        }
        let previous = index.checked_sub(1).and_then(|at| chars.get(at));
        let next_lower = chars.get(index + 1).is_some_and(|next| next.is_lowercase());
        let camel = previous.is_some_and(|prev| prev.is_lowercase() || prev.is_ascii_digit());
        let acronym_end = previous.is_some_and(|prev| prev.is_uppercase()) && next_lower;
        if c.is_uppercase() && (camel || acronym_end) {
            last_word.clear();
        }
        last_word.extend(c.to_lowercase());
    }
    ENDINGS.iter().any(|ending| last_word.ends_with(ending))
        || last_word == "authorization"
        || KEYS.contains(&last_word.as_str())
}

/// Remove control characters, bound the length, and hide URL credentials.
pub fn clean_text(text: &str, max: usize) -> String {
    let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
    match cleaned.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &cleaned[..end]),
        None => cleaned,
    }
}

pub fn mask_userinfo(value: &str) -> String {
    let mut masked = String::new();
    let mut rest = value;
    while let Some(index) = rest.find("://") {
        masked.push_str(&rest[..index + 3]);
        rest = &rest[index + 3..];
        if let Some(end) = userinfo_end(rest) {
            masked.push_str(MASK);
            rest = &rest[end..];
        }
    }
    masked.push_str(rest);
    masked
}

fn userinfo_end(after_scheme: &str) -> Option<usize> {
    let token = after_scheme.split_whitespace().next().unwrap_or_default();
    let authority = token.split(['/', '?', '#']).next().unwrap_or_default();
    if let Some(at) = authority.rfind('@') {
        return Some(at);
    }
    let first_at = token.find('@')?;
    let (_, after_colon) = authority.rsplit_once(':')?;
    if after_colon.is_empty() || after_colon.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let host = token[first_at + 1..]
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    Some(
        host.rfind('@')
            .map_or(first_at, |index| first_at + 1 + index),
    )
}

fn mask_arguments(raw: &str) -> String {
    raw.split(' ')
        .map(|argument| match argument.split_once('=') {
            Some((key, _)) if sensitive_key(key) => format!("{key}={MASK}"),
            _ => argument.to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn masked_value(key: &str, raw: &str) -> String {
    if sensitive_key(key) {
        return MASK.to_owned();
    }
    let command_line = matches!(
        key,
        "sun.java.command" | "JAVA_TOOL_OPTIONS" | "JDK_JAVA_OPTIONS" | "_JAVA_OPTIONS"
    );
    let raw = if command_line {
        mask_arguments(raw)
    } else {
        raw.to_owned()
    };
    clean_text(&mask_userinfo(&raw), 200)
}

/// Turn an Actuator property value into display text and mask it.
pub fn display_value(key: &str, value: &Value) -> String {
    let raw = match value {
        Value::String(text) => text.clone(),
        Value::Null => return String::new(),
        other => other.to_string(),
    };
    masked_value(key, &raw)
}

/// Mask sensitive members of a JSON details value before rendering it as text.
pub fn masked_details(value: &Value, depth: usize) -> Value {
    if depth > 4 {
        return Value::String("…".to_owned());
    }
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, item)| {
                    let masked = if sensitive_key(key) {
                        Value::String(MASK.to_owned())
                    } else {
                        masked_details(item, depth + 1)
                    };
                    (key.clone(), masked)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .take(12)
                .map(|item| masked_details(item, depth + 1))
                .collect(),
        ),
        Value::String(text) => Value::String(mask_userinfo(text)),
        other => other.clone(),
    }
}
