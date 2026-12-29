//! Read-only inspection of a running Spring Boot application through Actuator.

mod mask;
mod parse;
#[cfg(test)]
mod tests;

pub use mask::{MASK, masked_value, sensitive_key};
pub use parse::{
    Bean, CacheEntry, ConfigProps, HealthRow, Logger, Mapping, PropertySource, ScheduledTask,
    Snapshot,
};
use parse::{
    parse_beans, parse_caches, parse_conditions, parse_configprops, parse_env, parse_health,
    parse_info, parse_loggers, parse_mappings, parse_scheduled,
};
use serde_json::Value;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use url::Url;
use winc_plugin::Messages;

/// Endpoints read on every refresh, in display order.
pub const ENDPOINTS: [&str; 10] = [
    "health",
    "info",
    "beans",
    "mappings",
    "env",
    "configprops",
    "conditions",
    "loggers",
    "scheduledtasks",
    "caches",
];

/// A refresh failure with a locale key and a technical detail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeError {
    pub key: &'static str,
    pub detail: String,
}

impl RuntimeError {
    pub fn message(&self, messages: &Messages) -> String {
        messages.format(self.key, &[("detail", &self.detail)])
    }
}

/// Validate and normalise an Actuator base URL. Only HTTP(S) is accepted.
pub fn normalize_base_url(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let candidate = if raw.contains("://") {
        raw.to_owned()
    } else {
        format!("http://{raw}")
    };
    let mut url = Url::parse(&candidate).ok()?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return None;
    }
    url.set_query(None);
    url.set_fragment(None);
    let mut text = url.to_string();
    while text.ends_with('/') {
        text.pop();
    }
    Some(text)
}

fn authorization_header(token: Option<&str>) -> Option<String> {
    let token = token.map(str::trim).filter(|token| !token.is_empty())?;
    if token.starts_with("Basic ") || token.starts_with("Bearer ") {
        Some(token.to_owned())
    } else {
        Some(format!("Bearer {token}"))
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(2))
        .timeout(Duration::from_secs(5))
        .user_agent(concat!("winc-spring-boot/", env!("CARGO_PKG_VERSION")))
        .build()
}

enum EndpointResult {
    Json(Value),
    Missing(String),
    Failed(String),
}

fn fetch_endpoint(
    agent: &ureq::Agent,
    base: &str,
    endpoint: &str,
    authorization: Option<&str>,
) -> EndpointResult {
    let url = format!("{base}/{endpoint}");
    let mut request = agent.get(&url).set("Accept", "application/json");
    if let Some(header) = authorization {
        request = request.set("Authorization", header);
    }
    match request.call() {
        Ok(response) => match response.into_json::<Value>() {
            Ok(value) => EndpointResult::Json(value),
            Err(error) => EndpointResult::Failed(format!("{endpoint}: {error}")),
        },
        Err(ureq::Error::Status(code, _)) if matches!(code, 401 | 403 | 404 | 405) => {
            EndpointResult::Missing(format!("{endpoint} ({code})"))
        }
        Err(ureq::Error::Status(code, _)) => EndpointResult::Failed(format!("{endpoint} ({code})")),
        Err(ureq::Error::Transport(error)) => {
            EndpointResult::Failed(format!("{endpoint}: {error}"))
        }
    }
}

/// Fetch every Actuator endpoint from `base_url` and return a normalised snapshot.
pub fn fetch_snapshot(base_url: &str, token: Option<&str>) -> Result<Snapshot, RuntimeError> {
    let base = normalize_base_url(base_url).ok_or_else(|| RuntimeError {
        key: "runtime.error.url",
        detail: base_url.to_owned(),
    })?;
    let authorization = authorization_header(token);
    let agent = agent();
    let mut results: Vec<(&str, EndpointResult)> = Vec::with_capacity(ENDPOINTS.len());
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(ENDPOINTS.len());
        for endpoint in ENDPOINTS {
            let agent = &agent;
            let base = base.as_str();
            let authorization = authorization.as_deref();
            handles.push((
                endpoint,
                scope.spawn(move || fetch_endpoint(agent, base, endpoint, authorization)),
            ));
        }
        for (endpoint, handle) in handles {
            let result = handle.join().unwrap_or_else(|_| {
                EndpointResult::Failed(format!("{endpoint}: request thread panicked"))
            });
            results.push((endpoint, result));
        }
    });
    let mut snapshot = Snapshot {
        url: base,
        fetched_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs())
            .unwrap_or(0),
        ..Snapshot::default()
    };
    let mut data_count = 0usize;
    let mut transport_error: Option<String> = None;
    for (endpoint, result) in results {
        match result {
            EndpointResult::Json(value) => {
                data_count += 1;
                match endpoint {
                    "health" => {
                        let (status, rows) = parse_health(&value);
                        snapshot.health_status = status;
                        snapshot.health_rows = rows;
                    }
                    "info" => snapshot.info = parse_info(&value),
                    "beans" => snapshot.beans = parse_beans(&value),
                    "mappings" => snapshot.mappings = parse_mappings(&value),
                    "env" => {
                        let (profiles, sources, count) = parse_env(&value);
                        snapshot.active_profiles = profiles;
                        snapshot.property_sources = sources;
                        snapshot.property_count = count;
                    }
                    "configprops" => snapshot.config_props = parse_configprops(&value),
                    "conditions" => {
                        let (positive, negative) = parse_conditions(&value);
                        snapshot.positive_conditions = positive;
                        snapshot.negative_conditions = negative;
                    }
                    "loggers" => snapshot.loggers = parse_loggers(&value),
                    "scheduledtasks" => snapshot.scheduled = parse_scheduled(&value),
                    "caches" => snapshot.caches = parse_caches(&value),
                    _ => {}
                }
            }
            EndpointResult::Missing(label) => snapshot.missing.push(label),
            EndpointResult::Failed(detail) => {
                if detail.contains("Connection refused")
                    || detail.contains("Failed to connect")
                    || detail.contains("timed out")
                    || detail.contains("error sending request")
                {
                    transport_error.get_or_insert(detail.clone());
                }
                snapshot.missing.push(detail);
            }
        }
    }
    if data_count == 0 {
        if let Some(detail) = transport_error {
            return Err(RuntimeError {
                key: "runtime.error.unreachable",
                detail,
            });
        }
        return Err(RuntimeError {
            key: "runtime.error.no_endpoints",
            detail: snapshot.missing.join(", "),
        });
    }
    Ok(snapshot)
}
