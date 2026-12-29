//! Completion inside `application*.yml` / `application*.yaml` files.

use super::catalog::CatalogView;
use super::complete::{
    Completion, KIND_MODULE, KIND_PROPERTY, MAX_ITEMS, Range, before_cursor, group_segments, item,
    line_chars, value_items,
};

/// Complete keys or values at a 1-based line and column.
pub fn complete(view: &CatalogView<'_>, text: &str, line: usize, column: usize) -> Completion {
    let Some(chars) = line_chars(text, line) else {
        return Completion::empty();
    };
    let (before, cursor) = before_cursor(&chars, column);
    let before_chars: Vec<char> = before.chars().collect();
    let raw_indent = chars.iter().take_while(|ch| **ch == ' ').count();
    if chars.get(raw_indent).is_some_and(|ch| *ch == '\t') {
        return Completion::empty();
    }
    let trimmed = before.trim_start();
    if trimmed.starts_with('#') || trimmed == "---" || trimmed == "..." {
        return Completion::empty();
    }
    // A list item ("- key") shares the indentation of the key after the dash.
    let mut content_start = raw_indent;
    if before_chars.get(content_start).is_some_and(|ch| *ch == '-')
        && before_chars.get(content_start + 1) == Some(&' ')
    {
        content_start += 2;
        while before_chars.get(content_start) == Some(&' ') {
            content_start += 1;
        }
    }
    if content_start > cursor {
        return Completion::empty();
    }
    let parent = parent_keys(text, line, content_start);
    let colon = find_colon(&before_chars, content_start, cursor);
    if let Some(colon) = colon {
        let key_part: String = before_chars[content_start..colon].iter().collect();
        let key_part = key_part.trim();
        if key_part.is_empty() {
            return Completion::empty();
        }
        let mut full_key = parent.join(".");
        if !full_key.is_empty() {
            full_key.push('.');
        }
        full_key.push_str(key_part.trim_matches(|ch| ch == '"' || ch == '\''));
        let mut value_start = colon + 1;
        while value_start < cursor && matches!(before_chars[value_start], ' ' | '\t') {
            value_start += 1;
        }
        let start_index = value_start.min(cursor);
        let prefix: String = before_chars[start_index..cursor].iter().collect();
        let mut value_end = cursor;
        while value_end < chars.len() && !chars[value_end].is_whitespace() {
            value_end += 1;
        }
        let range = Range {
            line,
            start: start_index + 1,
            end: value_end + 1,
        };
        return value_items(view, &full_key, &prefix, range);
    }
    // Key position. Dots typed on the line may name a flat prefix (`spring.datasource`).
    let typed: String = before_chars[content_start..cursor].iter().collect();
    if typed.chars().any(char::is_whitespace) {
        return Completion::empty();
    }
    let parts: Vec<&str> = typed.split('.').collect();
    let prefix_segment = parts.last().copied().unwrap_or_default();
    let mut base_parts = parent;
    for part in &parts[..parts.len().saturating_sub(1)] {
        if !part.is_empty() {
            base_parts.push((*part).to_owned());
        }
    }
    let (segments, more) = group_segments(view, &base_parts, prefix_segment);
    let segment_len = prefix_segment.chars().count();
    let start_index = cursor.saturating_sub(segment_len);
    let mut token_end = cursor.min(chars.len());
    while token_end < chars.len() && is_yaml_key_char(chars[token_end]) {
        token_end += 1;
    }
    let mut after = token_end;
    while after < chars.len() && chars[after] == ' ' {
        after += 1;
    }
    let has_colon_after = chars.get(after) == Some(&':');
    let range = Range {
        line,
        start: start_index + 1,
        end: token_end + 1,
    };
    let mut items = Vec::new();
    for (segment, info) in segments {
        if items.len() >= MAX_ITEMS {
            break;
        }
        let mut full_key = base_parts.join(".");
        if !full_key.is_empty() {
            full_key.push('.');
        }
        full_key.push_str(&segment);
        let leaf = info.property.is_some();
        let insert = if has_colon_after {
            segment.clone()
        } else if leaf || info.children == 0 {
            format!("{segment}: ")
        } else {
            format!("{segment}:")
        };
        let kind = if leaf || info.children == 0 {
            KIND_PROPERTY
        } else {
            KIND_MODULE
        };
        items.push(item(
            &segment,
            kind,
            &info.detail(),
            Some(&info.documentation(&full_key)),
            &insert,
            range,
        ));
    }
    let incomplete = more || items.len() >= MAX_ITEMS;
    Completion { items, incomplete }
}

fn is_yaml_key_char(ch: char) -> bool {
    !matches!(ch, ':' | '#' | ' ' | '\t')
}

fn find_colon(chars: &[char], from: usize, cursor: usize) -> Option<usize> {
    let mut quote: Option<char> = None;
    let mut index = from;
    let limit = cursor.min(chars.len());
    while index < limit {
        let ch = chars[index];
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == ':' {
            // A key separator is followed by whitespace, another space or the cursor.
            if index + 1 >= limit
                || matches!(chars.get(index + 1), Some(' ') | Some('\t') | Some('\r'))
            {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

/// Keys from previous lines that enclose the current line's indentation.
fn parent_keys(text: &str, line: usize, current_indent: usize) -> Vec<String> {
    let mut stack: Vec<(usize, String)> = Vec::new();
    let mut lines = text.split('\n');
    for raw in lines.by_ref().take(line.saturating_sub(1)) {
        let stripped = raw.trim_start_matches(' ');
        if stripped.is_empty()
            || stripped.starts_with('#')
            || stripped.starts_with('\t')
            || stripped == "---"
            || stripped == "..."
        {
            continue;
        }
        let mut indent = raw.len() - stripped.len();
        let mut content = stripped;
        if let Some(rest) = content.strip_prefix("- ") {
            indent += 2;
            content = rest.trim_start_matches(' ');
        }
        if indent >= current_indent {
            continue;
        }
        let Some((key_part, _)) = split_yaml_key(content) else {
            continue;
        };
        let key = key_part
            .trim()
            .trim_matches(|ch| ch == '"' || ch == '\'')
            .to_owned();
        if key.is_empty() {
            continue;
        }
        while stack.last().is_some_and(|(top, _)| *top >= indent) {
            stack.pop();
        }
        stack.push((indent, key));
    }
    stack.into_iter().map(|(_, key)| key).collect()
}

fn split_yaml_key(line: &str) -> Option<(&str, &str)> {
    let mut quote: Option<char> = None;
    for (index, ch) in line.char_indices() {
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == ':' {
            return Some((&line[..index], &line[index + 1..]));
        }
    }
    None
}
