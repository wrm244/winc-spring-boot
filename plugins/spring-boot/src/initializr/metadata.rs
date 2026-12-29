//! Fetching and normalising Spring Initializr metadata.

use super::form::{InitError, metadata_url};
use serde_json::Value;
use std::time::Duration;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dependency {
    pub id: String,
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Category {
    pub name: String,
    pub dependencies: Vec<Dependency>,
}

#[derive(Clone, Debug, Default)]
pub struct Metadata {
    pub types: Vec<Choice>,
    pub java_versions: Vec<Choice>,
    pub boot_versions: Vec<Choice>,
    pub packagings: Vec<Choice>,
    pub categories: Vec<Category>,
    pub default_type: String,
    pub default_java: String,
}

const KNOWN_TYPES: [&str; 3] = ["maven-project", "gradle-project", "gradle-project-kotlin"];
const MAX_CATEGORIES: usize = 40;
const MAX_DEPENDENCIES: usize = 100;

/// Build choices offered when metadata has not been loaded yet.
pub fn type_choices(metadata: Option<&Metadata>) -> Vec<Choice> {
    if let Some(metadata) = metadata
        && !metadata.types.is_empty()
    {
        return metadata.types.clone();
    }
    vec![
        Choice {
            id: "maven-project".to_owned(),
            name: "Maven".to_owned(),
        },
        Choice {
            id: "gradle-project".to_owned(),
            name: "Gradle - Groovy".to_owned(),
        },
        Choice {
            id: "gradle-project-kotlin".to_owned(),
            name: "Gradle - Kotlin".to_owned(),
        },
    ]
}

/// Java choices from metadata, always containing the current form value.
pub fn java_choices(metadata: Option<&Metadata>, current: &str) -> Vec<Choice> {
    if let Some(metadata) = metadata
        && !metadata.java_versions.is_empty()
    {
        let mut choices = metadata.java_versions.clone();
        if !choices.iter().any(|choice| choice.id == current) {
            choices.push(Choice {
                id: current.to_owned(),
                name: current.to_owned(),
            });
        }
        return choices;
    }
    ["17", "21", "25"]
        .iter()
        .map(|version| Choice {
            id: (*version).to_owned(),
            name: (*version).to_owned(),
        })
        .collect()
}

pub fn packaging_choices(metadata: Option<&Metadata>) -> Vec<Choice> {
    if let Some(metadata) = metadata
        && !metadata.packagings.is_empty()
    {
        return metadata.packagings.clone();
    }
    ["jar", "war"]
        .iter()
        .map(|value| Choice {
            id: (*value).to_owned(),
            name: (*value).to_owned(),
        })
        .collect()
}

pub fn parse_metadata(value: &Value) -> Metadata {
    let section = |key: &str| -> (String, Vec<Choice>) {
        let Some(node) = value.get(key) else {
            return (String::new(), Vec::new());
        };
        let default = node
            .get("default")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let choices = node
            .get("values")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| {
                        let id = item.get("id").and_then(Value::as_str)?.to_owned();
                        let name = item
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or(&id)
                            .to_owned();
                        Some(Choice { id, name })
                    })
                    .collect()
            })
            .unwrap_or_default();
        (default, choices)
    };
    let (default_type, mut types) = section("type");
    if !types.is_empty() {
        let filtered: Vec<Choice> = types
            .iter()
            .filter(|choice| KNOWN_TYPES.contains(&choice.id.as_str()))
            .cloned()
            .collect();
        if !filtered.is_empty() {
            types = filtered;
        }
    }
    types.truncate(8);
    let (default_java, java_versions) = section("javaVersion");
    let (_, boot_versions) = section("bootVersion");
    let (default_packaging, packagings) = section("packaging");
    let default_type = if types.iter().any(|choice| choice.id == default_type) {
        default_type
    } else {
        types
            .first()
            .map(|choice| choice.id.clone())
            .unwrap_or_else(|| "maven-project".to_owned())
    };
    let default_java = if java_versions.iter().any(|choice| choice.id == default_java) {
        default_java
    } else {
        java_versions
            .first()
            .map(|choice| choice.id.clone())
            .unwrap_or_else(|| "17".to_owned())
    };
    let mut packagings = packagings;
    if packagings.is_empty() {
        packagings = vec![
            Choice {
                id: "jar".to_owned(),
                name: "Jar".to_owned(),
            },
            Choice {
                id: "war".to_owned(),
                name: "War".to_owned(),
            },
        ];
    }
    let _ = default_packaging;
    let mut categories = Vec::new();
    if let Some(groups) = value
        .get("dependencies")
        .and_then(|deps| deps.get("values"))
        .and_then(Value::as_array)
    {
        for group in groups {
            if categories.len() >= MAX_CATEGORIES {
                break;
            }
            let name = group
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("Other")
                .to_owned();
            let mut dependencies = Vec::new();
            collect_dependencies(group, &mut dependencies);
            if !dependencies.is_empty() {
                categories.push(Category { name, dependencies });
            }
        }
    }
    Metadata {
        types,
        java_versions,
        boot_versions: boot_versions.into_iter().take(12).collect(),
        packagings,
        categories,
        default_type,
        default_java,
    }
}

fn collect_dependencies(node: &Value, out: &mut Vec<Dependency>) {
    let Some(values) = node.get("values").and_then(Value::as_array) else {
        return;
    };
    for item in values {
        if out.len() >= MAX_DEPENDENCIES {
            return;
        }
        if let Some(id) = item.get("id").and_then(Value::as_str) {
            out.push(Dependency {
                id: id.to_owned(),
                name: item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(id)
                    .to_owned(),
                description: item
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            });
        } else if item.get("values").is_some() {
            collect_dependencies(item, out);
        }
    }
}

pub fn fetch_metadata(base_url: &str) -> Result<Metadata, InitError> {
    let url = metadata_url(base_url)?;
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(4))
        .timeout(Duration::from_secs(10))
        .user_agent(concat!("winc-spring-boot/", env!("CARGO_PKG_VERSION")))
        .build();
    let response = agent
        .get(&url)
        .set("Accept", "application/json")
        .call()
        .map_err(|error| InitError::Http(error.to_string()))?;
    let value: Value = response
        .into_json()
        .map_err(|error| InitError::Http(format!("invalid metadata: {error}")))?;
    let metadata = parse_metadata(&value);
    if metadata.categories.is_empty() && metadata.types.is_empty() {
        return Err(InitError::Http("metadata contained no choices".to_owned()));
    }
    Ok(metadata)
}
