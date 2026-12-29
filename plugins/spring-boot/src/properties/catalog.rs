//! Spring Boot configuration metadata bundled with the plugin and project overrides.

use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const MAX_METADATA_FILE: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    pub name: String,
    pub ty: String,
    pub default: String,
    /// Empty, `w:<replacement>` (warning) or `e:<replacement>` (error).
    pub deprecation: String,
    pub description: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deprecation<'a> {
    pub error: bool,
    pub replacement: &'a str,
}

impl Property {
    pub fn deprecation(&self) -> Option<Deprecation<'_>> {
        let (error, rest) = match self.deprecation.as_bytes().first() {
            Some(b'e') => (true, &self.deprecation[1..]),
            Some(b'w') => (false, &self.deprecation[1..]),
            _ => return None,
        };
        let replacement = rest.strip_prefix(':').unwrap_or(rest);
        Some(Deprecation { error, replacement })
    }

    pub fn is_boolean(&self) -> bool {
        matches!(
            self.ty.as_str(),
            "Boolean" | "boolean" | "java.lang.Boolean"
        )
    }

    pub fn detail(&self) -> String {
        let mut parts = Vec::new();
        if !self.ty.is_empty() {
            parts.push(self.ty.clone());
        } else {
            parts.push("property".to_owned());
        }
        if !self.default.is_empty() {
            parts.push(format!("default {}", self.default));
        }
        if self.deprecation().is_some() {
            parts.push("deprecated".to_owned());
        }
        parts.join(" · ")
    }

    pub fn documentation(&self) -> String {
        let mut out = format!("`{}`", self.name);
        if !self.ty.is_empty() {
            out.push_str(&format!(" ({})", self.ty));
        }
        if !self.description.is_empty() {
            out.push_str(&format!("\n\n{}", self.description));
        }
        if !self.default.is_empty() {
            out.push_str(&format!("\n\nDefault: `{}`", self.default));
        }
        if let Some(deprecation) = self.deprecation() {
            if deprecation.replacement.is_empty() {
                out.push_str("\n\nDeprecated.");
            } else {
                out.push_str(&format!(
                    "\n\nDeprecated: use `{}` instead.",
                    deprecation.replacement
                ));
            }
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct Catalog {
    pub entries: Vec<Property>,
    index: HashMap<String, usize>,
    hints: HashMap<String, Vec<String>>,
}

impl Catalog {
    pub fn load() -> Self {
        Self::parse(include_str!("../../data/boot-properties.tsv"))
    }

    pub fn parse(tsv: &str) -> Self {
        let mut entries: Vec<Property> = Vec::new();
        let mut hints: HashMap<String, Vec<String>> = HashMap::new();
        for line in tsv.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix('@') {
                let mut parts = rest.split('\t');
                if let Some(name) = parts.next() {
                    let values: Vec<String> = parts
                        .map(|value| value.trim().to_owned())
                        .filter(|value| !value.is_empty())
                        .collect();
                    if !name.is_empty() && !values.is_empty() {
                        hints.insert(name.to_owned(), values);
                    }
                }
                continue;
            }
            let mut fields = line.splitn(5, '\t');
            let Some(name) = fields.next().filter(|name| !name.is_empty()) else {
                continue;
            };
            let property = Property {
                name: name.to_owned(),
                ty: fields.next().unwrap_or_default().trim().to_owned(),
                default: fields.next().unwrap_or_default().trim().to_owned(),
                deprecation: fields.next().unwrap_or_default().trim().to_owned(),
                description: fields.next().unwrap_or_default().trim().to_owned(),
            };
            entries.push(property);
        }
        entries.sort_by(|left, right| left.name.cmp(&right.name));
        entries.dedup_by(|left, right| left.name == right.name);
        let index = entries
            .iter()
            .enumerate()
            .map(|(at, property)| (property.name.clone(), at))
            .collect();
        Self {
            entries,
            index,
            hints,
        }
    }

    pub fn get(&self, name: &str) -> Option<&Property> {
        self.index.get(name).map(|at| &self.entries[*at])
    }

    pub fn hints_for(&self, name: &str) -> Option<&[String]> {
        self.hints.get(name).map(Vec::as_slice)
    }
}

/// Configuration metadata contributed by the open workspace's
/// `spring-configuration-metadata.json` and `additional-spring-configuration-metadata.json`.
#[derive(Clone, Debug, Default)]
pub struct ProjectMetadata {
    pub entries: HashMap<String, Property>,
    pub hints: HashMap<String, Vec<String>>,
}

impl ProjectMetadata {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.hints.is_empty()
    }

    pub fn merge_json(&mut self, value: &Value) {
        if let Some(properties) = value.get("properties").and_then(Value::as_array) {
            for item in properties {
                let Some(name) = item.get("name").and_then(Value::as_str) else {
                    continue;
                };
                if name.is_empty() {
                    continue;
                }
                let ty = item
                    .get("type")
                    .and_then(Value::as_str)
                    .map(simple_type)
                    .unwrap_or_default();
                let default = match item.get("defaultValue") {
                    Some(Value::String(text)) => text.clone(),
                    Some(Value::Null) | None => String::new(),
                    Some(other) => other.to_string(),
                };
                let deprecation = match item.get("deprecation") {
                    Some(Value::Object(map)) => {
                        let level = map
                            .get("level")
                            .and_then(Value::as_str)
                            .unwrap_or("warning");
                        let replacement = map
                            .get("replacement")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        format!(
                            "{}:{}",
                            if level == "error" { "e" } else { "w" },
                            replacement
                        )
                    }
                    Some(Value::Bool(true)) => "w:".to_owned(),
                    _ => String::new(),
                };
                self.entries.insert(
                    name.to_owned(),
                    Property {
                        name: name.to_owned(),
                        ty,
                        default,
                        deprecation,
                        description: item
                            .get("description")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned(),
                    },
                );
            }
        }
        if let Some(hints) = value.get("hints").and_then(Value::as_array) {
            for hint in hints {
                let Some(name) = hint.get("name").and_then(Value::as_str) else {
                    continue;
                };
                let values: Vec<String> = hint
                    .get("values")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.get("value").and_then(Value::as_str))
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default();
                if !name.is_empty() && !values.is_empty() {
                    self.hints.insert(name.to_owned(), values);
                }
            }
        }
    }
}

fn simple_type(raw: &str) -> String {
    let raw = raw.trim();
    let short = raw.rsplit('.').next().unwrap_or(raw);
    short.replace('$', ".").replace(' ', "")
}

/// Read configuration metadata files from the given application folders and workspace root.
pub fn read_project_metadata(app_dirs: &[PathBuf], workspace: Option<&Path>) -> ProjectMetadata {
    let mut metadata = ProjectMetadata::default();
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut roots: Vec<PathBuf> = Vec::new();
    for dir in app_dirs {
        roots.push(dir.join("src/main/resources/META-INF"));
    }
    if let Some(workspace) = workspace {
        roots.push(workspace.join("src/main/resources/META-INF"));
        if let Ok(entries) = fs::read_dir(workspace) {
            for entry in entries.filter_map(Result::ok) {
                let meta = entry.path().join("src/main/resources/META-INF");
                if meta.is_dir() {
                    roots.push(meta);
                }
            }
        }
    }
    for root in roots {
        for file in [
            "spring-configuration-metadata.json",
            "additional-spring-configuration-metadata.json",
        ] {
            let path = root.join(file);
            if !path.is_file() || seen.contains(&path) {
                continue;
            }
            seen.push(path.clone());
            let Ok(handle) = fs::File::open(&path) else {
                continue;
            };
            let mut bytes = Vec::new();
            if handle
                .take(MAX_METADATA_FILE)
                .read_to_end(&mut bytes)
                .is_err()
            {
                continue;
            }
            if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
                metadata.merge_json(&value);
            }
        }
    }
    metadata
}

/// The bundled catalog plus the current project's metadata overrides.
#[derive(Clone, Copy)]
pub struct CatalogView<'a> {
    pub base: &'a Catalog,
    pub overlay: &'a ProjectMetadata,
}

impl<'a> CatalogView<'a> {
    pub fn new(base: &'a Catalog, overlay: &'a ProjectMetadata) -> Self {
        Self { base, overlay }
    }

    pub fn get(&self, name: &str) -> Option<&'a Property> {
        self.overlay
            .entries
            .get(name)
            .or_else(|| self.base.get(name))
    }

    pub fn hints_for(&self, name: &str) -> Option<&'a [String]> {
        self.overlay
            .hints
            .get(name)
            .map(Vec::as_slice)
            .or_else(|| self.base.hints_for(name))
    }

    /// Names starting with `prefix`, sorted, up to `limit`; the flag reports more matches.
    pub fn matching(&self, prefix: &str, limit: usize) -> (Vec<(&'a str, &'a Property)>, bool) {
        let start = self
            .base
            .entries
            .partition_point(|property| property.name.as_str() < prefix);
        let mut names: Vec<&str> = Vec::new();
        for property in &self.base.entries[start..] {
            if !property.name.starts_with(prefix) {
                break;
            }
            if !self.overlay.entries.contains_key(&property.name) {
                names.push(&property.name);
            }
        }
        for name in self.overlay.entries.keys() {
            if name.starts_with(prefix) {
                names.push(name);
            }
        }
        names.sort_unstable();
        let total = names.len();
        names.truncate(limit);
        let items = names
            .into_iter()
            .filter_map(|name| self.get(name).map(|property| (name, property)))
            .collect();
        (items, total > limit)
    }
}

pub fn catalog() -> &'static Catalog {
    static CATALOG: LazyLock<Catalog> = LazyLock::new(Catalog::load);
    &CATALOG
}
