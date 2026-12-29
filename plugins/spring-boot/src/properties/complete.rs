//! Shared completion primitives for `.properties` and YAML documents.

use super::catalog::{CatalogView, Property};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const KIND_MODULE: u32 = 9;
pub const KIND_PROPERTY: u32 = 10;
pub const KIND_VALUE: u32 = 12;

pub const MAX_ITEMS: usize = 300;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Completion {
    pub items: Vec<Value>,
    pub incomplete: bool,
}

impl Completion {
    pub fn empty() -> Self {
        Self::default()
    }
}

/// A replacement range inside the completion line, 1-based line and column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

impl Range {
    pub fn json(&self) -> Value {
        json!({
            "start": {"line": self.line, "column": self.start},
            "end": {"line": self.line, "column": self.end}
        })
    }
}

pub fn item(
    label: &str,
    kind: u32,
    detail: &str,
    documentation: Option<&str>,
    insert_text: &str,
    range: Range,
) -> Value {
    let mut value = json!({
        "label": label,
        "kind": kind,
        "detail": detail,
        "insertText": insert_text,
        "filterText": label,
        "range": range.json(),
    });
    if let Some(documentation) = documentation.filter(|text| !text.is_empty()) {
        value["documentation"] = Value::String(documentation.to_owned());
    }
    value
}

/// The target line split into characters, plus the 1-based line number.
pub fn line_chars(text: &str, line: usize) -> Option<Vec<char>> {
    let raw = text.split('\n').nth(line.checked_sub(1)?)?;
    Some(raw.chars().collect())
}

/// Text before the cursor on the target line, and the cursor's character index.
pub fn before_cursor(line: &[char], column: usize) -> (String, usize) {
    let index = column.saturating_sub(1).min(line.len());
    (line[..index].iter().collect(), index)
}

pub fn common_keys(view: &CatalogView<'_>) -> Vec<&'static str> {
    const KEYS: [&str; 42] = [
        "server.port",
        "server.servlet.context-path",
        "spring.application.name",
        "spring.profiles.active",
        "spring.datasource.url",
        "spring.datasource.username",
        "spring.datasource.password",
        "spring.datasource.driver-class-name",
        "spring.jpa.hibernate.ddl-auto",
        "spring.jpa.show-sql",
        "spring.jpa.open-in-view",
        "spring.jpa.properties.hibernate.dialect",
        "logging.level.root",
        "logging.file.name",
        "logging.pattern.console",
        "management.server.port",
        "management.endpoints.web.exposure.include",
        "management.endpoint.health.show-details",
        "spring.cache.type",
        "spring.data.redis.host",
        "spring.data.redis.port",
        "spring.rabbitmq.host",
        "spring.kafka.bootstrap-servers",
        "spring.security.user.name",
        "spring.thymeleaf.cache",
        "spring.servlet.multipart.max-file-size",
        "spring.servlet.multipart.max-request-size",
        "spring.jackson.default-property-inclusion",
        "spring.config.import",
        "spring.web.resources.static-locations",
        "spring.main.banner-mode",
        "spring.main.web-application-type",
        "spring.mvc.pathmatch.matching-strategy",
        "spring.sql.init.mode",
        "spring.flyway.enabled",
        "spring.liquibase.enabled",
        "spring.batch.job.enabled",
        "spring.quartz.auto-startup",
        "spring.mail.host",
        "spring.mail.port",
        "spring.ldap.urls",
        "spring.graphql.path",
    ];
    KEYS.into_iter()
        .filter(|key| view.get(key).is_some())
        .collect()
}

const VALUE_HINTS: &[(&str, &[&str])] = &[
    (
        "spring.jpa.hibernate.ddl-auto",
        &["none", "validate", "update", "create", "create-drop"],
    ),
    ("spring.main.banner-mode", &["off", "console", "log"]),
    (
        "spring.main.web-application-type",
        &["servlet", "reactive", "none"],
    ),
    (
        "spring.mvc.pathmatch.matching-strategy",
        &["ant_path_matcher", "path_pattern_parser"],
    ),
    ("spring.sql.init.mode", &["always", "embedded", "never"]),
    (
        "spring.cache.type",
        &["none", "simple", "caffeine", "redis"],
    ),
    ("spring.flyway.enabled", &["true", "false"]),
    ("spring.liquibase.enabled", &["true", "false"]),
];

fn value_row(
    value: &str,
    detail: &str,
    documentation: Option<&str>,
) -> (String, String, Option<String>) {
    (
        value.to_owned(),
        detail.to_owned(),
        documentation.map(str::to_owned),
    )
}

/// Candidate values for a configuration key, ignoring the typed prefix.
pub fn value_candidates(
    view: &CatalogView<'_>,
    key: &str,
) -> Vec<(String, String, Option<String>)> {
    let property = view.get(key);
    let detail = property
        .map(|prop| prop.ty.clone())
        .filter(|ty| !ty.is_empty())
        .unwrap_or_else(|| "value".to_owned());
    let documentation = property.map(Property::documentation);
    let mut values: Vec<(String, String, Option<String>)> = Vec::new();
    if let Some(hints) = view.hints_for(key) {
        for value in hints {
            values.push(value_row(value, &detail, documentation.as_deref()));
        }
    }
    if values.is_empty() {
        if key.starts_with("logging.level.") {
            let detail = "level".to_owned();
            for level in ["trace", "debug", "info", "warn", "error", "fatal", "off"] {
                values.push(value_row(level, &detail, documentation.as_deref()));
            }
        } else if property.is_some_and(Property::is_boolean) {
            for value in ["true", "false"] {
                values.push(value_row(value, &detail, documentation.as_deref()));
            }
        } else if let Some((_, hints)) = VALUE_HINTS.iter().find(|(name, _)| *name == key) {
            for value in *hints {
                values.push(value_row(value, &detail, documentation.as_deref()));
            }
        }
    }
    values
}

/// Build value completion items for `prefix`, replacing `range`.
pub fn value_items(view: &CatalogView<'_>, key: &str, prefix: &str, range: Range) -> Completion {
    let lowered = prefix.to_lowercase();
    let mut items = Vec::new();
    for (value, detail, documentation) in value_candidates(view, key) {
        if !lowered.is_empty() && !value.to_lowercase().starts_with(&lowered) {
            continue;
        }
        items.push(item(
            &value,
            KIND_VALUE,
            &detail,
            documentation.as_deref(),
            &value,
            range,
        ));
        if items.len() >= MAX_ITEMS {
            break;
        }
    }
    Completion {
        items,
        incomplete: false,
    }
}

/// Group matching full keys by the next dotted segment under `base`.
pub fn group_segments<'a>(
    view: &CatalogView<'a>,
    base: &[String],
    prefix_segment: &str,
) -> (BTreeMap<String, SegmentInfo<'a>>, bool) {
    let base_prefix = if base.is_empty() {
        String::new()
    } else {
        format!("{}.", base.join("."))
    };
    let search = format!("{base_prefix}{prefix_segment}");
    let (matches, more) = view.matching(&search, 5000);
    let mut segments: BTreeMap<String, SegmentInfo<'a>> = BTreeMap::new();
    for (name, property) in matches {
        let Some(remainder) = name.strip_prefix(&base_prefix) else {
            continue;
        };
        let (segment, rest) = match remainder.split_once('.') {
            Some((segment, rest)) => (segment, Some(rest)),
            None => (remainder, None),
        };
        if segment.is_empty() || !segment.starts_with(prefix_segment) {
            continue;
        }
        let entry = segments
            .entry(segment.to_owned())
            .or_insert_with(|| SegmentInfo {
                property: None,
                children: 0,
                examples: Vec::new(),
            });
        if let Some(rest) = rest {
            entry.children += 1;
            if entry.examples.len() < 3 && rest.split('.').count() <= 2 {
                entry.examples.push(format!("{segment}.{rest}"));
            }
        } else {
            entry.property = Some((name.to_owned(), property));
        }
    }
    (segments, more)
}

#[derive(Clone, Debug)]
pub struct SegmentInfo<'a> {
    /// Set when the segment itself is a complete property name.
    pub property: Option<(String, &'a Property)>,
    pub children: usize,
    pub examples: Vec<String>,
}

impl<'a> SegmentInfo<'a> {
    pub fn detail(&self) -> String {
        if let Some((_, property)) = &self.property {
            return property.detail();
        }
        format!("group · {} properties", self.children)
    }

    pub fn documentation(&self, full_key: &str) -> String {
        if let Some((_, property)) = &self.property {
            return property.documentation();
        }
        let mut text = format!("`{full_key}` — group of {} properties", self.children);
        if !self.examples.is_empty() {
            text.push_str("\n\nExamples: ");
            text.push_str(
                &self
                    .examples
                    .iter()
                    .map(|example| format!("`{example}`"))
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
        text
    }
}
