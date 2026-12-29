//! Completion inside `application*.properties` files.

use super::catalog::CatalogView;
use super::complete::{
    Completion, KIND_PROPERTY, MAX_ITEMS, Range, before_cursor, common_keys, item, line_chars,
    value_items,
};

/// Complete keys or values at a 1-based line and column.
pub fn complete(view: &CatalogView<'_>, text: &str, line: usize, column: usize) -> Completion {
    let Some(chars) = line_chars(text, line) else {
        return Completion::empty();
    };
    let (before, cursor) = before_cursor(&chars, column);
    let trimmed_start = before.len() - before.trim_start().len();
    if before[trimmed_start..].starts_with('#') || before[trimmed_start..].starts_with('!') {
        return Completion::empty();
    }
    let start = before[..trimmed_start].chars().count();
    let before_chars: Vec<char> = before.chars().collect();
    // Find the first unescaped separator (`=`, `:`) or whitespace after the key.
    let mut separator = None;
    let mut index = start;
    while index < before_chars.len() {
        let ch = before_chars[index];
        if ch == '\\' {
            index += 2;
            continue;
        }
        if ch == '=' || ch == ':' || ch.is_whitespace() {
            separator = Some(index);
            break;
        }
        index += 1;
    }
    if let Some(sep) = separator {
        let key: String = before_chars[start..sep].iter().collect();
        let key = key.trim();
        if key.is_empty() {
            return Completion::empty();
        }
        let mut value_start = sep + 1;
        while value_start < cursor && matches!(before_chars[value_start], ' ' | '\t') {
            value_start += 1;
        }
        let prefix: String = before_chars[value_start.min(cursor)..cursor]
            .iter()
            .collect();
        let mut value_end = cursor;
        while value_end < chars.len() && !chars[value_end].is_whitespace() {
            value_end += 1;
        }
        let range = Range {
            line,
            start: value_start.min(cursor) + 1,
            end: value_end + 1,
        };
        return value_items(view, key, &prefix, range);
    }
    // Key position.
    let prefix: String = before_chars[start..cursor.min(before_chars.len())]
        .iter()
        .collect();
    let mut key_end = cursor.min(chars.len());
    while key_end < chars.len() && is_key_char(chars[key_end]) {
        key_end += 1;
    }
    let range = Range {
        line,
        start: start + 1,
        end: key_end + 1,
    };
    if prefix.is_empty() {
        let items = common_keys(view)
            .into_iter()
            .filter_map(|name| {
                let property = view.get(name)?;
                Some(item(
                    name,
                    KIND_PROPERTY,
                    &property.detail(),
                    Some(&property.documentation()),
                    name,
                    range,
                ))
            })
            .collect();
        return Completion {
            items,
            incomplete: false,
        };
    }
    let (matches, more) = view.matching(&prefix, MAX_ITEMS);
    let items = matches
        .into_iter()
        .map(|(name, property)| {
            item(
                name,
                KIND_PROPERTY,
                &property.detail(),
                Some(&property.documentation()),
                name,
                range,
            )
        })
        .collect();
    Completion {
        items,
        incomplete: more,
    }
}

fn is_key_char(ch: char) -> bool {
    !matches!(ch, '=' | ':' | '#' | '!' | ' ' | '\t')
}
