//! Page node builders shared by the dashboard, runtime and Initializr views.

pub mod dashboard;
pub mod initializr;
pub mod runconfig;
pub mod runtime;

use serde_json::{Value, json};
use winc_plugin::Messages;

pub fn clip(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

pub fn tr(messages: &Messages, key: &str) -> String {
    messages.text(key).to_owned()
}

pub fn trf(messages: &Messages, key: &str, args: &[(&str, &str)]) -> String {
    messages.format(key, args)
}

pub fn heading(text: impl Into<String>) -> Value {
    json!({"type": "heading", "text": clip(&text.into(), 200)})
}

pub fn text(text: impl Into<String>) -> Value {
    json!({"type": "text", "text": clip(&text.into(), 2000)})
}

pub fn muted(text: impl Into<String>) -> Value {
    json!({"type": "text", "muted": true, "text": clip(&text.into(), 2000)})
}

pub fn separator() -> Value {
    json!({"type": "separator"})
}

pub fn button(id: &str, label: &str, icon: Option<&str>, primary: bool, disabled: bool) -> Value {
    let mut node = json!({
        "type": "button",
        "id": id,
        "text": clip(label, 200),
        "disabled": disabled,
    });
    if let Some(icon) = icon {
        node["icon"] = Value::String(icon.to_owned());
    }
    if primary {
        node["primary"] = Value::Bool(true);
    }
    node
}

pub fn subtle_button(id: &str, label: &str, icon: Option<&str>, disabled: bool) -> Value {
    let mut node = button(id, label, icon, false, disabled);
    node["subtle"] = Value::Bool(true);
    node
}

pub fn input(id: &str, label: &str, value: &str, placeholder: &str) -> Value {
    let mut node = json!({
        "type": "input",
        "id": id,
        "value": clip(value, 4000),
    });
    if !label.is_empty() {
        node["label"] = Value::String(clip(label, 200));
    }
    if !placeholder.is_empty() {
        node["placeholder"] = Value::String(clip(placeholder, 200));
    }
    node
}

pub fn checkbox(id: &str, label: &str, value: bool) -> Value {
    json!({"type": "checkbox", "id": id, "label": clip(label, 200), "value": value})
}

pub fn select_dropdown(
    id: &str,
    label: &str,
    options: &[String],
    selected: Option<usize>,
) -> Value {
    let selected = selected.unwrap_or(0).min(options.len().saturating_sub(1));
    let mut node = json!({
        "type": "select",
        "id": id,
        "kind": "dropdown",
        "options": options.iter().take(1000).map(|option| clip(option, 200)).collect::<Vec<_>>(),
        "value": selected,
    });
    if !label.is_empty() {
        node["label"] = Value::String(clip(label, 200));
    }
    node
}

pub fn select_multi(id: &str, label: &str, options: &[String], selected: &[usize]) -> Value {
    let options: Vec<String> = options
        .iter()
        .take(100)
        .map(|option| clip(option, 200))
        .collect();
    let value: Vec<usize> = selected
        .iter()
        .copied()
        .filter(|index| *index < options.len())
        .collect();
    let mut node = json!({
        "type": "select",
        "id": id,
        "kind": "multi",
        "options": options,
        "value": value,
    });
    if !label.is_empty() {
        node["label"] = Value::String(clip(label, 200));
    }
    node
}

pub fn code(id: Option<&str>, text: &str, language: &str, max_chars: usize) -> Value {
    let body = if text.trim().is_empty() {
        "—".to_owned()
    } else {
        clip(text, max_chars)
    };
    let mut node = json!({"type": "code", "text": body});
    if !language.is_empty() {
        node["language"] = Value::String(language.to_owned());
    }
    if let Some(id) = id {
        node["id"] = Value::String(id.to_owned());
    }
    node
}

/// Build a table node; empty row lists yield `None` so callers can show a hint.
pub fn table(
    id: &str,
    caption: Option<&str>,
    head: &[&str],
    rows: Vec<Vec<String>>,
) -> Option<Value> {
    let rows: Vec<Vec<String>> = rows
        .into_iter()
        .take(250)
        .map(|row| row.into_iter().map(|cell| clip(&cell, 240)).collect())
        .collect();
    if rows.is_empty() || head.is_empty() {
        return None;
    }
    let mut node = json!({
        "type": "table",
        "id": id,
        "head": [head.iter().map(|cell| clip(cell, 80)).collect::<Vec<_>>()],
        "body": rows,
    });
    if let Some(caption) = caption.filter(|caption| !caption.is_empty()) {
        node["caption"] = Value::String(clip(caption, 200));
    }
    Some(node)
}

pub fn tabs(id: &str, titles: &[String], selected: usize, children: Vec<Value>) -> Value {
    let count = titles.len().min(children.len()).max(1);
    let selected = selected.min(count.saturating_sub(1));
    json!({
        "type": "tabs",
        "id": id,
        "titles": titles.iter().take(count).map(|title| clip(title, 100)).collect::<Vec<_>>(),
        "selected": selected,
        "children": children.into_iter().take(count).collect::<Vec<_>>(),
    })
}

pub fn tree(id: &str, selected: Option<&str>, items: Vec<Value>) -> Value {
    let mut node = json!({"type": "tree", "id": id, "items": items});
    if let Some(selected) = selected {
        node["selected"] = Value::String(selected.to_owned());
    }
    node
}

pub fn tree_item(id: &str, text: &str, detail: &str, tooltip: &str) -> Value {
    let mut item = json!({
        "id": clip(id, 900),
        "text": clip(text, 200),
    });
    if !detail.is_empty() {
        item["detail"] = Value::String(clip(detail, 200));
    }
    if !tooltip.is_empty() {
        item["tooltip"] = Value::String(clip(tooltip, 500));
    }
    item
}

pub fn row(id: Option<&str>, gap: u32, children: Vec<Value>) -> Value {
    let mut node = json!({"type": "box", "direction": "row", "gap": gap, "children": children});
    if let Some(id) = id {
        node["id"] = Value::String(id.to_owned());
    }
    node
}

pub fn column(id: Option<&str>, gap: u32, children: Vec<Value>) -> Value {
    let mut node = json!({"type": "box", "gap": gap, "children": children});
    if let Some(id) = id {
        node["id"] = Value::String(id.to_owned());
    }
    node
}

/// A styled container: `surface` for side lists, `card` for the selected detail or form.
pub fn panel(id: Option<&str>, style: &str, gap: u32, children: Vec<Value>) -> Value {
    let mut node = json!({"type": "box", "style": style, "gap": gap, "children": children});
    if let Some(id) = id {
        node["id"] = Value::String(id.to_owned());
    }
    node
}
