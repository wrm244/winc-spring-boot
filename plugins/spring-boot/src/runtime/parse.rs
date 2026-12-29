//! Normalising Spring Boot 2.x and 3.x Actuator JSON into display rows.

use super::mask::{clean_text, display_value, masked_details};
use serde_json::Value;
use std::collections::HashMap;

const MAX_BEANS: usize = 1500;
const MAX_MAPPINGS: usize = 1200;
const MAX_SOURCES: usize = 80;
const MAX_PROPERTIES_PER_SOURCE: usize = 150;
const MAX_LOGGERS: usize = 1000;

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub url: String,
    pub fetched_at: u64,
    pub missing: Vec<String>,
    pub active_profiles: Vec<String>,
    pub info: Vec<(String, String)>,
    pub health_status: Option<String>,
    pub health_rows: Vec<HealthRow>,
    pub beans: Vec<Bean>,
    pub mappings: Vec<Mapping>,
    pub property_sources: Vec<PropertySource>,
    pub property_count: usize,
    pub config_props: Vec<ConfigProps>,
    pub positive_conditions: usize,
    pub negative_conditions: usize,
    pub loggers: Vec<Logger>,
    pub scheduled: Vec<ScheduledTask>,
    pub caches: Vec<CacheEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HealthRow {
    pub component: String,
    pub status: String,
    pub details: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bean {
    pub context: String,
    pub name: String,
    pub type_name: String,
    pub scope: String,
    pub dependencies: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapping {
    pub context: String,
    pub methods: String,
    pub path: String,
    pub handler: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropertySource {
    pub name: String,
    pub shown: usize,
    pub total: usize,
    pub properties: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigProps {
    pub context: String,
    pub prefix: String,
    pub count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Logger {
    pub name: String,
    pub configured: String,
    pub effective: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScheduledTask {
    pub kind: String,
    pub target: String,
    pub schedule: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheEntry {
    pub manager: String,
    pub name: String,
    pub target: String,
}

fn contexts(value: &Value) -> Vec<(String, &Value)> {
    match value.get("contexts").and_then(Value::as_object) {
        Some(map) => map.iter().map(|(name, ctx)| (name.clone(), ctx)).collect(),
        None => vec![(String::new(), value)],
    }
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub fn parse_info(value: &Value) -> Vec<(String, String)> {
    let map = match value {
        Value::Object(map) => map,
        _ => return Vec::new(),
    };
    let mut rows = Vec::new();
    for (key, item) in map {
        if key.starts_with('_') || rows.len() >= 24 {
            continue;
        }
        let raw = match item {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        rows.push((clean_text(key, 80), display_value(key, &Value::String(raw))));
    }
    rows
}

pub fn parse_health(value: &Value) -> (Option<String>, Vec<HealthRow>) {
    let status = value
        .get("status")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let mut rows = Vec::new();
    if let Some(status) = &status {
        rows.push(HealthRow {
            component: "application".to_owned(),
            status: status.clone(),
            details: String::new(),
        });
    }
    if let Some(components) = value.get("components").and_then(Value::as_object) {
        let mut stack: Vec<(String, &Value, usize)> = components
            .iter()
            .rev()
            .map(|(name, item)| (name.clone(), item, 0usize))
            .collect();
        while let Some((path, item, depth)) = stack.pop() {
            if rows.len() >= 200 {
                break;
            }
            let status = item
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("UNKNOWN");
            let details = item
                .get("details")
                .map(|details| {
                    let masked = masked_details(details, 0);
                    clean_text(&masked.to_string(), 160)
                })
                .unwrap_or_default();
            rows.push(HealthRow {
                component: path.clone(),
                status: status.to_owned(),
                details,
            });
            if depth < 4
                && let Some(children) = item.get("components").and_then(Value::as_object)
            {
                for (name, child) in children.iter().rev() {
                    stack.push((format!("{path}/{name}"), child, depth + 1));
                }
            }
        }
    }
    (status, rows)
}

pub fn parse_beans(value: &Value) -> Vec<Bean> {
    let mut beans = Vec::new();
    for (context, ctx) in contexts(value) {
        let Some(map) = ctx.get("beans").and_then(Value::as_object) else {
            continue;
        };
        for (name, bean) in map {
            if beans.len() >= MAX_BEANS {
                break;
            }
            let dependencies = bean
                .get("dependencies")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .take(24)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            beans.push(Bean {
                context: context.clone(),
                name: name.clone(),
                type_name: bean
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                scope: bean
                    .get("scope")
                    .and_then(Value::as_str)
                    .unwrap_or("singleton")
                    .to_owned(),
                dependencies,
            });
        }
    }
    beans.sort_by(|left, right| {
        left.context
            .cmp(&right.context)
            .then_with(|| left.name.cmp(&right.name))
    });
    beans
}

pub fn parse_mappings(value: &Value) -> Vec<Mapping> {
    let mut mappings = Vec::new();
    for (context, ctx) in contexts(value) {
        let Some(map) = ctx.get("mappings").and_then(Value::as_object) else {
            continue;
        };
        for key in ["dispatcherServlets", "dispatcherHandlers"] {
            let Some(groups) = map.get(key).and_then(Value::as_object) else {
                continue;
            };
            for (group, entries) in groups {
                let Some(list) = entries.as_array() else {
                    continue;
                };
                for entry in list {
                    if mappings.len() >= MAX_MAPPINGS {
                        break;
                    }
                    add_mapping(&mut mappings, &context, &format!("{key}/{group}"), entry);
                }
            }
        }
    }
    mappings
}

fn add_mapping(mappings: &mut Vec<Mapping>, context: &str, group: &str, entry: &Value) {
    let conditions = entry
        .get("details")
        .and_then(|details| details.get("requestMappingConditions"));
    let methods: Vec<String> = conditions
        .and_then(|conditions| conditions.get("methods"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let patterns: Vec<String> = conditions
        .and_then(|conditions| conditions.get("patterns"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let handler = handler_name(entry);
    let method_text = if methods.is_empty() {
        "*".to_owned()
    } else {
        methods.join(",")
    };
    if patterns.is_empty() {
        let predicate = entry
            .get("predicate")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let (predicate_methods, predicate_path) = split_predicate(predicate);
        let methods = if predicate_methods.is_empty() {
            "*".to_owned()
        } else {
            predicate_methods
        };
        let path = if predicate_path.is_empty() {
            predicate.to_owned()
        } else {
            predicate_path
        };
        mappings.push(Mapping {
            context: context.to_owned(),
            methods,
            path: clean_text(&path, 160),
            handler: clean_text(&format!("{group} {handler}"), 160)
                .trim()
                .to_owned(),
        });
        return;
    }
    for pattern in patterns {
        mappings.push(Mapping {
            context: context.to_owned(),
            methods: method_text.clone(),
            path: clean_text(&pattern, 160),
            handler: clean_text(&format!("{group} {handler}"), 160)
                .trim()
                .to_owned(),
        });
    }
}

fn handler_name(entry: &Value) -> String {
    if let Some(method) = entry
        .get("details")
        .and_then(|details| details.get("handlerMethod"))
    {
        let class = method
            .get("className")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let name = method
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !class.is_empty() || !name.is_empty() {
            return format!("{class}#{name}");
        }
    }
    entry
        .get("handler")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// `{GET [/users], POST [/users]}` → (`GET,POST`, `/users`).
fn split_predicate(predicate: &str) -> (String, String) {
    let trimmed = predicate
        .trim()
        .trim_start_matches('{')
        .trim_end_matches('}');
    let mut methods = Vec::new();
    let mut path = String::new();
    let mut rest = trimmed;
    while let Some(open) = rest.find('[') {
        let head = rest[..open].trim();
        let method = head.split(',').next().unwrap_or_default().trim();
        if matches!(
            method,
            "GET" | "POST" | "PUT" | "DELETE" | "PATCH" | "HEAD" | "OPTIONS" | "TRACE"
        ) && !methods.iter().any(|existing| existing == method)
        {
            methods.push(method.to_owned());
        }
        let Some(close) = rest[open + 1..].find(']') else {
            break;
        };
        if path.is_empty() {
            path = rest[open + 1..open + 1 + close].trim().to_owned();
        }
        rest = &rest[open + 1 + close + 1..];
    }
    (methods.join(","), path)
}

pub fn parse_env(value: &Value) -> (Vec<String>, Vec<PropertySource>, usize) {
    let profiles = value
        .get("activeProfiles")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let mut sources = Vec::new();
    let mut total = 0usize;
    if let Some(list) = value.get("propertySources").and_then(Value::as_array) {
        for source in list {
            if sources.len() >= MAX_SOURCES {
                break;
            }
            let name = source
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let Some(map) = source.get("properties").and_then(Value::as_object) else {
                continue;
            };
            let source_total = map.len();
            total += source_total;
            let mut rows = Vec::new();
            for (key, item) in map {
                if rows.len() >= MAX_PROPERTIES_PER_SOURCE {
                    break;
                }
                let raw = item.get("value").unwrap_or(item);
                rows.push((key.clone(), display_value(key, raw)));
            }
            sources.push(PropertySource {
                name,
                shown: rows.len(),
                total: source_total,
                properties: rows,
            });
        }
    }
    (profiles, sources, total)
}

pub fn parse_configprops(value: &Value) -> Vec<ConfigProps> {
    let mut rows = Vec::new();
    for (context, ctx) in contexts(value) {
        let Some(beans) = ctx.get("beans").and_then(Value::as_object) else {
            continue;
        };
        for (key, bean) in beans {
            if rows.len() >= 300 {
                break;
            }
            let prefix = bean
                .get("prefix")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| key.clone());
            let count = bean
                .get("properties")
                .and_then(Value::as_object)
                .map(|map| map.len())
                .unwrap_or(0);
            rows.push(ConfigProps {
                context: context.clone(),
                prefix,
                count,
            });
        }
    }
    rows
}

pub fn parse_conditions(value: &Value) -> (usize, usize) {
    let mut positive = 0usize;
    let mut negative = 0usize;
    for (_, ctx) in contexts(value) {
        positive += ctx
            .get("positiveMatches")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        negative += ctx
            .get("negativeMatches")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
    }
    (positive, negative)
}

pub fn parse_loggers(value: &Value) -> Vec<Logger> {
    let Some(map) = value.get("loggers").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut loggers: Vec<Logger> = map
        .iter()
        .filter_map(|(name, item)| {
            let configured = item
                .get("configuredLevel")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let effective = item
                .get("effectiveLevel")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            (!effective.is_empty() || !configured.is_empty()).then(|| Logger {
                name: name.clone(),
                configured,
                effective,
            })
        })
        .collect();
    loggers.sort_by(|left, right| {
        let rank = |logger: &Logger| {
            if logger.name == "ROOT" {
                0
            } else if !logger.configured.is_empty() {
                1
            } else {
                2
            }
        };
        rank(left)
            .cmp(&rank(right))
            .then_with(|| left.name.cmp(&right.name))
    });
    loggers.truncate(MAX_LOGGERS);
    loggers
}

pub fn parse_scheduled(value: &Value) -> Vec<ScheduledTask> {
    let mut tasks = Vec::new();
    let mut scopes: Vec<&Value> = vec![value];
    if let Some(contexts) = value.get("contexts").and_then(Value::as_object) {
        scopes = contexts.values().collect();
    }
    for scope in scopes {
        for kind in ["cron", "fixedDelay", "fixedRate", "custom"] {
            let Some(entries) = scope.get(kind).and_then(Value::as_array) else {
                continue;
            };
            for entry in entries {
                if tasks.len() >= 100 {
                    return tasks;
                }
                let target = entry
                    .get("runnable")
                    .and_then(|runnable| runnable.get("target"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let schedule = match kind {
                    "cron" => text(entry.get("expression").unwrap_or(&Value::Null)),
                    "fixedDelay" => {
                        let delay = text(entry.get("delay").unwrap_or(&Value::Null));
                        let initial = text(entry.get("initialDelay").unwrap_or(&Value::Null));
                        format!("delay {delay}ms, initial {initial}ms")
                    }
                    "fixedRate" => {
                        let interval = text(entry.get("interval").unwrap_or(&Value::Null));
                        let initial = entry.get("initialDelay").map(text).unwrap_or_default();
                        format!("interval {interval}ms, initial {initial}ms")
                    }
                    _ => entry.to_string(),
                };
                tasks.push(ScheduledTask {
                    kind: kind.to_owned(),
                    target: clean_text(target, 140),
                    schedule: clean_text(&schedule, 100),
                });
            }
        }
    }
    tasks
}

pub fn parse_caches(value: &Value) -> Vec<CacheEntry> {
    let mut entries = Vec::new();
    let managers = value
        .get("cacheManagers")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let managers: HashMap<String, Value> = managers.into_iter().collect();
    let mut names: Vec<&String> = managers.keys().collect();
    names.sort();
    for manager in names {
        let Some(caches) = managers[manager].get("caches").and_then(Value::as_object) else {
            continue;
        };
        for (name, cache) in caches {
            if entries.len() >= 200 {
                return entries;
            }
            entries.push(CacheEntry {
                manager: manager.clone(),
                name: name.clone(),
                target: cache
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            });
        }
    }
    entries
}
