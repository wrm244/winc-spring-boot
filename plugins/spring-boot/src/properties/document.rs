//! Tracking documents Winc follows for configuration completion.

use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub struct FollowedDoc {
    pub text: String,
    pub revision: u64,
    pub path: Option<String>,
    pub language: String,
}

impl FollowedDoc {
    pub fn from_opened(params: &Value) -> Option<(u64, Self)> {
        let id = params.get("document")?.as_u64()?;
        let doc = Self {
            text: params
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            revision: params.get("revision").and_then(Value::as_u64).unwrap_or(0),
            path: params
                .get("path")
                .and_then(Value::as_str)
                .map(str::to_owned),
            language: params
                .get("language")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        };
        Some((id, doc))
    }

    /// Apply a `winc/documentChanged` notification. Supports both full text and
    /// incremental changes with 1-based line/column positions counted in characters.
    pub fn apply_changed(&mut self, params: &Value) {
        if let Some(revision) = params.get("revision").and_then(Value::as_u64) {
            self.revision = revision;
        }
        if let Some(text) = params.get("text").and_then(Value::as_str) {
            self.text = text.to_owned();
            return;
        }
        let Some(changes) = params.get("changes").and_then(Value::as_array) else {
            return;
        };
        for change in changes {
            let (Some(start), Some(end), Some(replacement)) = (
                change.get("start"),
                change.get("end"),
                change.get("text").and_then(Value::as_str),
            ) else {
                continue;
            };
            apply_change(&mut self.text, start, end, replacement);
        }
    }
}

/// Character offset of a 1-based line and column. Columns count Unicode scalar values.
pub fn offset(text: &str, line: u64, column: u64) -> Option<usize> {
    let line = usize::try_from(line).ok()?.checked_sub(1)?;
    let column = usize::try_from(column).ok()?.checked_sub(1)?;
    let mut start = 0usize;
    for _ in 0..line {
        let newline = text[start..].find('\n')?;
        start += newline + 1;
    }
    let end = text[start..]
        .find('\n')
        .map(|at| start + at)
        .unwrap_or(text.len());
    let row = &text[start..end];
    let char_count = row.chars().count();
    if column > char_count {
        return None;
    }
    let byte = row
        .char_indices()
        .nth(column)
        .map(|(at, _)| at)
        .unwrap_or(row.len());
    Some(start + byte)
}

pub fn apply_change(text: &mut String, start: &Value, end: &Value, replacement: &str) -> bool {
    let position =
        |node: &Value| Some((node.get("line")?.as_u64()?, node.get("column")?.as_u64()?));
    let (Some((start_line, start_column)), Some((end_line, end_column))) =
        (position(start), position(end))
    else {
        return false;
    };
    let (Some(from), Some(to)) = (
        offset(text, start_line, start_column),
        offset(text, end_line, end_column),
    ) else {
        return false;
    };
    if from > to || to > text.len() {
        return false;
    }
    text.replace_range(from..to, replacement);
    true
}

#[cfg(test)]
#[test]
fn applies_incremental_changes_in_order() {
    let mut text = "server.port=8080\nspring.application.name=demo\n".to_owned();
    let changes = serde_json::json!([
        {"start": {"line": 1, "column": 13}, "end": {"line": 1, "column": 17}, "text": "9090"},
        {"start": {"line": 2, "column": 25}, "end": {"line": 2, "column": 29}, "text": "app"}
    ]);
    let mut doc = FollowedDoc {
        text: std::mem::take(&mut text),
        ..Default::default()
    };
    doc.apply_changed(&serde_json::json!({"revision": 2, "changes": changes}));
    assert_eq!(doc.text, "server.port=9090\nspring.application.name=app\n");
    assert_eq!(doc.revision, 2);
    assert_eq!(offset(&doc.text, 1, 13), Some(12));
    assert_eq!(offset(&doc.text, 1, 14), Some(13));
    assert_eq!(offset(&doc.text, 99, 1), None);
}
