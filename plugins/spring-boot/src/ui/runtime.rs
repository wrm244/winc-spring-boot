//! The Spring Boot Runtime page: Actuator overview, beans, mappings, configuration,
//! health and loggers, with filtering and refresh controls.

use super::{
    button, clip, code, column, input, muted, row, select_dropdown, table, tabs, text, tr, trf,
};
use crate::plugin::state::{RuntimeView, State};
use crate::runtime::{Bean, HealthRow, Logger, Mapping, PropertySource, Snapshot};
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};
use winc_plugin::Messages;

const MAX_ROWS: usize = 200;
const TAB_COUNT: usize = 6;

const TAB_KEYS: [&str; TAB_COUNT] = [
    "runtime.tab.overview",
    "runtime.tab.beans",
    "runtime.tab.mappings",
    "runtime.tab.config",
    "runtime.tab.health",
    "runtime.tab.loggers",
];

pub fn render(state: &State, messages: &Messages) -> Vec<Value> {
    let mut nodes = Vec::new();
    if state.apps.is_empty() {
        nodes.push(muted(tr(messages, "runtime.no_apps")));
        nodes.push(muted(tr(messages, "runtime.no_apps.hint")));
        return nodes;
    }
    let selected_index = state
        .selected_app
        .as_ref()
        .and_then(|id| state.apps.iter().position(|app| &app.id == id))
        .unwrap_or(0);
    let selected = state.apps.get(selected_index);
    let options: Vec<String> = state.apps.iter().map(|app| app.name.clone()).collect();
    nodes.push(select_dropdown(
        "rt-app",
        &tr(messages, "runtime.app"),
        &options,
        Some(selected_index),
    ));
    let Some(app) = selected else {
        return nodes;
    };
    let view = state.runtime_view(&app.id);
    let default_url = state.default_actuator_url(&app.id);
    let url_placeholder = default_url
        .clone()
        .unwrap_or_else(|| tr(messages, "runtime.url.placeholder"));
    nodes.push(input(
        "rt-url",
        &tr(messages, "runtime.url"),
        &view.url_override,
        &url_placeholder,
    ));
    nodes.push(row(
        None,
        4,
        vec![
            button(
                "rt-refresh",
                &tr(messages, "runtime.refresh"),
                Some("winc:refresh"),
                true,
                view.fetching,
            ),
            button(
                "rt-open",
                &tr(messages, "runtime.open"),
                Some("winc:open"),
                false,
                state.app_url_for(&app.id).is_none(),
            ),
        ],
    ));
    nodes.push(status_node(state, &view, messages));
    let Some(snapshot) = &view.snapshot else {
        nodes.push(muted(tr(messages, "runtime.empty")));
        nodes.push(code(
            None,
            "management.endpoints.web.exposure.include=health,info,beans,mappings,env,configprops,conditions,loggers,scheduledtasks,caches",
            "properties",
            400,
        ));
        nodes.push(muted(tr(messages, "runtime.empty_hint")));
        return nodes;
    };
    if effective_url(state, &app.id, &view).as_deref() != Some(snapshot.url.as_str())
        && view.error.is_none()
        && !view.fetching
    {
        nodes.push(muted(tr(messages, "runtime.url_changed")));
    }
    nodes.push(input(
        "rt-filter",
        &tr(messages, "runtime.filter"),
        &view.filter,
        &tr(messages, "runtime.filter.placeholder"),
    ));
    let tab = view.tab.min(TAB_COUNT - 1);
    let titles: Vec<String> = TAB_KEYS.iter().map(|key| tr(messages, key)).collect();
    let children: Vec<Value> = (0..TAB_COUNT)
        .map(|index| {
            let children = tab_content(&view, snapshot, index, messages);
            column(None, 4, children)
        })
        .collect();
    nodes.push(tabs("rt-tabs", &titles, tab, children));
    nodes
}

pub fn effective_url(state: &State, app_id: &str, view: &RuntimeView) -> Option<String> {
    let override_value = view.url_override.trim();
    if !override_value.is_empty() {
        return crate::runtime::normalize_base_url(override_value);
    }
    state
        .default_actuator_url(app_id)
        .and_then(|url| crate::runtime::normalize_base_url(&url))
}

fn status_node(state: &State, view: &RuntimeView, messages: &Messages) -> Value {
    let message = if view.fetching {
        tr(messages, "runtime.status.fetching")
    } else if let Some(error) = &view.error {
        error.message(messages)
    } else if let Some(snapshot) = &view.snapshot {
        let age = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs())
            .unwrap_or(0)
            .saturating_sub(snapshot.fetched_at);
        let mut summary = trf(
            messages,
            "runtime.status.ready",
            &[
                ("age", &format!("{age}s")),
                ("beans", &snapshot.beans.len().to_string()),
                ("mappings", &snapshot.mappings.len().to_string()),
                ("properties", &snapshot.property_count.to_string()),
            ],
        );
        if !snapshot.missing.is_empty() {
            let missing = clip(&snapshot.missing.join(", "), 300);
            summary.push_str(&trf(
                messages,
                "runtime.status.missing",
                &[("missing", &missing)],
            ));
        }
        summary
    } else {
        let selected_id = state.selected_app.as_deref().unwrap_or_default();
        let default_url = state.default_actuator_url(selected_id);
        match default_url {
            Some(url) => trf(messages, "runtime.status.idle_url", &[("url", &url)]),
            None => tr(messages, "runtime.status.idle"),
        }
    };
    let mut node = text(message);
    node["id"] = Value::String("rt-status".to_owned());
    node
}

fn tab_content(
    view: &RuntimeView,
    snapshot: &Snapshot,
    tab: usize,
    messages: &Messages,
) -> Vec<Value> {
    match tab {
        0 => overview(snapshot, messages),
        1 => beans_table(snapshot, &view.filter, messages),
        2 => mappings_table(snapshot, &view.filter, messages),
        3 => config_table(snapshot, &view.filter, messages),
        4 => health_table(snapshot, &view.filter, messages),
        _ => loggers_table(snapshot, &view.filter, messages),
    }
}

fn overview(snapshot: &Snapshot, messages: &Messages) -> Vec<Value> {
    let mut children = Vec::new();
    let rows = vec![
        vec![tr(messages, "runtime.overview.app"), snapshot.url.clone()],
        vec![
            tr(messages, "runtime.overview.health"),
            snapshot
                .health_status
                .clone()
                .unwrap_or_else(|| "—".to_owned()),
        ],
        vec![
            tr(messages, "runtime.overview.profiles"),
            join_or_dash(&snapshot.active_profiles),
        ],
        vec![
            tr(messages, "runtime.overview.beans"),
            snapshot.beans.len().to_string(),
        ],
        vec![
            tr(messages, "runtime.overview.mappings"),
            snapshot.mappings.len().to_string(),
        ],
        vec![
            tr(messages, "runtime.overview.properties"),
            snapshot.property_count.to_string(),
        ],
        vec![
            tr(messages, "runtime.overview.configprops"),
            snapshot.config_props.len().to_string(),
        ],
        vec![
            tr(messages, "runtime.overview.conditions"),
            format!(
                "{} / {}",
                snapshot.positive_conditions, snapshot.negative_conditions
            ),
        ],
        vec![
            tr(messages, "runtime.overview.loggers"),
            snapshot.loggers.len().to_string(),
        ],
        vec![
            tr(messages, "runtime.overview.scheduled"),
            snapshot.scheduled.len().to_string(),
        ],
        vec![
            tr(messages, "runtime.overview.caches"),
            snapshot.caches.len().to_string(),
        ],
        vec![
            tr(messages, "runtime.overview.missing"),
            join_or_dash(&snapshot.missing),
        ],
    ];
    if let Some(table) = table(
        "rt-overview",
        None,
        &[
            &tr(messages, "runtime.column.item"),
            &tr(messages, "runtime.column.value"),
        ],
        rows,
    ) {
        children.push(table);
    }
    if !snapshot.info.is_empty() {
        let rows = snapshot
            .info
            .iter()
            .map(|(key, value)| vec![clip(key, 120), clip(value, 240)])
            .collect();
        if let Some(table) = table(
            "rt-info",
            Some(&tr(messages, "runtime.info")),
            &[
                &tr(messages, "runtime.column.key"),
                &tr(messages, "runtime.column.value"),
            ],
            rows,
        ) {
            children.push(table);
        }
    }
    if !snapshot.health_rows.is_empty() {
        children.push(count_node(
            "rt-overview-health-count",
            &trf(
                messages,
                "runtime.health_summary",
                &[(
                    "status",
                    snapshot.health_status.as_deref().unwrap_or("UNKNOWN"),
                )],
            ),
        ));
    }
    if !snapshot.scheduled.is_empty() {
        let rows = snapshot
            .scheduled
            .iter()
            .take(30)
            .map(|task| {
                vec![
                    task.kind.clone(),
                    task.target.clone(),
                    task.schedule.clone(),
                ]
            })
            .collect();
        if let Some(table) = table(
            "rt-scheduled",
            Some(&tr(messages, "runtime.scheduled")),
            &[
                &tr(messages, "runtime.column.kind"),
                &tr(messages, "runtime.column.target"),
                &tr(messages, "runtime.column.schedule"),
            ],
            rows,
        ) {
            children.push(table);
        }
    }
    if !snapshot.caches.is_empty() {
        let rows = snapshot
            .caches
            .iter()
            .take(30)
            .map(|cache| {
                vec![
                    cache.manager.clone(),
                    cache.name.clone(),
                    cache.target.clone(),
                ]
            })
            .collect();
        if let Some(table) = table(
            "rt-caches",
            Some(&tr(messages, "runtime.caches")),
            &[
                &tr(messages, "runtime.column.manager"),
                &tr(messages, "runtime.column.name"),
                &tr(messages, "runtime.column.target"),
            ],
            rows,
        ) {
            children.push(table);
        }
    }
    if !snapshot.config_props.is_empty() {
        let prefixes: Vec<String> = snapshot
            .config_props
            .iter()
            .take(20)
            .map(|entry| format!("{} ({})", entry.prefix, entry.count))
            .collect();
        children.push(muted(trf(
            messages,
            "runtime.configprops_line",
            &[("prefixes", &prefixes.join(", "))],
        )));
    }
    children
}

fn join_or_dash(values: &[String]) -> String {
    if values.is_empty() {
        "—".to_owned()
    } else {
        clip(&values.join(", "), 500)
    }
}

fn count_node(id: &str, message: &str) -> Value {
    let mut node = muted(message);
    node["id"] = Value::String(id.to_owned());
    node
}

fn count_line(id: &str, label: &str, shown: usize, total: usize, messages: &Messages) -> Value {
    let showing = trf(
        messages,
        "runtime.showing",
        &[("shown", &shown.to_string()), ("total", &total.to_string())],
    );
    count_node(id, &format!("{label}: {showing}"))
}

fn beans_table(snapshot: &Snapshot, filter: &str, messages: &Messages) -> Vec<Value> {
    let needle = filter.trim().to_lowercase();
    let matching: Vec<&Bean> = snapshot
        .beans
        .iter()
        .filter(|bean| {
            needle.is_empty()
                || bean.name.to_lowercase().contains(&needle)
                || bean.type_name.to_lowercase().contains(&needle)
                || bean.scope.to_lowercase().contains(&needle)
                || bean
                    .dependencies
                    .iter()
                    .any(|dep| dep.to_lowercase().contains(&needle))
        })
        .collect();
    let rows = matching
        .iter()
        .take(MAX_ROWS)
        .map(|bean| {
            vec![
                clip(&bean.name, 120),
                clip(&bean.type_name, 160),
                bean.scope.clone(),
                clip(&bean.dependencies.join(", "), 160),
            ]
        })
        .collect();
    let mut children = vec![count_line(
        "rt-count",
        &tr(messages, "runtime.beans"),
        matching.len().min(MAX_ROWS),
        snapshot.beans.len(),
        messages,
    )];
    if let Some(table) = table(
        "rt-table",
        None,
        &[
            &tr(messages, "runtime.column.bean"),
            &tr(messages, "runtime.column.type"),
            &tr(messages, "runtime.column.scope"),
            &tr(messages, "runtime.column.depends"),
        ],
        rows,
    ) {
        children.push(table);
    } else {
        children.push(muted(tr(messages, "runtime.no_matches")));
    }
    children
}

fn mappings_table(snapshot: &Snapshot, filter: &str, messages: &Messages) -> Vec<Value> {
    let needle = filter.trim().to_lowercase();
    let matching: Vec<&Mapping> = snapshot
        .mappings
        .iter()
        .filter(|mapping| {
            needle.is_empty()
                || mapping.methods.to_lowercase().contains(&needle)
                || mapping.path.to_lowercase().contains(&needle)
                || mapping.handler.to_lowercase().contains(&needle)
        })
        .collect();
    let rows = matching
        .iter()
        .take(MAX_ROWS)
        .map(|mapping| {
            vec![
                mapping.methods.clone(),
                clip(&mapping.path, 120),
                clip(&mapping.handler, 160),
            ]
        })
        .collect();
    let mut children = vec![count_line(
        "rt-count",
        &tr(messages, "runtime.mappings"),
        matching.len().min(MAX_ROWS),
        snapshot.mappings.len(),
        messages,
    )];
    if let Some(table) = table(
        "rt-table",
        None,
        &[
            &tr(messages, "runtime.column.methods"),
            &tr(messages, "runtime.column.path"),
            &tr(messages, "runtime.column.handler"),
        ],
        rows,
    ) {
        children.push(table);
    } else {
        children.push(muted(tr(messages, "runtime.no_matches")));
    }
    children
}

fn config_table(snapshot: &Snapshot, filter: &str, messages: &Messages) -> Vec<Value> {
    let needle = filter.trim().to_lowercase();
    let active = join_or_dash(&snapshot.active_profiles);
    let mut children = vec![muted(trf(
        messages,
        "runtime.active_profiles",
        &[("profiles", &active)],
    ))];
    let source_rows = snapshot
        .property_sources
        .iter()
        .map(|source: &PropertySource| {
            vec![
                clip(&source.name, 160),
                format!("{} / {}", source.shown, source.total),
            ]
        })
        .collect();
    if let Some(table) = table(
        "rt-sources",
        Some(&tr(messages, "runtime.property_sources")),
        &[
            &tr(messages, "runtime.column.source"),
            &tr(messages, "runtime.column.properties"),
        ],
        source_rows,
    ) {
        children.push(table);
    }
    let mut matching: Vec<(String, String, String)> = Vec::new();
    let mut total = 0usize;
    for source in &snapshot.property_sources {
        for (key, value) in &source.properties {
            total += 1;
            if needle.is_empty()
                || source.name.to_lowercase().contains(&needle)
                || key.to_lowercase().contains(&needle)
                || value.to_lowercase().contains(&needle)
            {
                matching.push((source.name.clone(), key.clone(), value.clone()));
            }
        }
    }
    children.push(count_line(
        "rt-count",
        &tr(messages, "runtime.properties"),
        matching.len().min(MAX_ROWS),
        total,
        messages,
    ));
    let rows = matching
        .iter()
        .take(MAX_ROWS)
        .map(|(source, key, value)| vec![clip(source, 120), clip(key, 120), clip(value, 160)])
        .collect();
    if let Some(table) = table(
        "rt-table",
        None,
        &[
            &tr(messages, "runtime.column.source"),
            &tr(messages, "runtime.column.key"),
            &tr(messages, "runtime.column.value"),
        ],
        rows,
    ) {
        children.push(table);
    } else if total > 0 {
        children.push(muted(tr(messages, "runtime.no_matches")));
    }
    children
}

fn health_table(snapshot: &Snapshot, filter: &str, messages: &Messages) -> Vec<Value> {
    let needle = filter.trim().to_lowercase();
    let matching: Vec<&HealthRow> = snapshot
        .health_rows
        .iter()
        .filter(|row| {
            needle.is_empty()
                || row.component.to_lowercase().contains(&needle)
                || row.status.to_lowercase().contains(&needle)
                || row.details.to_lowercase().contains(&needle)
        })
        .collect();
    let rows = matching
        .iter()
        .take(MAX_ROWS)
        .map(|row| {
            vec![
                clip(&row.component, 120),
                row.status.clone(),
                clip(&row.details, 160),
            ]
        })
        .collect();
    let mut children = vec![count_line(
        "rt-count",
        &tr(messages, "runtime.health"),
        matching.len().min(MAX_ROWS),
        snapshot.health_rows.len(),
        messages,
    )];
    if let Some(table) = table(
        "rt-table",
        None,
        &[
            &tr(messages, "runtime.column.component"),
            &tr(messages, "runtime.column.status"),
            &tr(messages, "runtime.column.details"),
        ],
        rows,
    ) {
        children.push(table);
    } else {
        children.push(muted(tr(messages, "runtime.no_matches")));
    }
    children
}

fn loggers_table(snapshot: &Snapshot, filter: &str, messages: &Messages) -> Vec<Value> {
    let needle = filter.trim().to_lowercase();
    let base: Vec<&Logger> = snapshot
        .loggers
        .iter()
        .filter(|logger| {
            !needle.is_empty() || logger.name == "ROOT" || !logger.configured.is_empty()
        })
        .collect();
    let matching: Vec<&Logger> = base
        .iter()
        .copied()
        .filter(|logger| {
            needle.is_empty()
                || logger.name.to_lowercase().contains(&needle)
                || logger.configured.to_lowercase().contains(&needle)
                || logger.effective.to_lowercase().contains(&needle)
        })
        .collect();
    let rows = matching
        .iter()
        .take(MAX_ROWS)
        .map(|logger| {
            vec![
                clip(&logger.name, 160),
                dash(&logger.configured),
                dash(&logger.effective),
            ]
        })
        .collect();
    let mut children = vec![count_line(
        "rt-count",
        &tr(messages, "runtime.loggers"),
        matching.len().min(MAX_ROWS),
        base.len(),
        messages,
    )];
    if let Some(table) = table(
        "rt-table",
        None,
        &[
            &tr(messages, "runtime.column.logger"),
            &tr(messages, "runtime.column.configured"),
            &tr(messages, "runtime.column.effective"),
        ],
        rows,
    ) {
        children.push(table);
    } else {
        children.push(muted(tr(messages, "runtime.no_matches")));
    }
    children
}

fn dash(value: &str) -> String {
    if value.is_empty() {
        "—".to_owned()
    } else {
        value.to_owned()
    }
}

/// Updated table and count nodes while the filter input changes.
pub fn filter_updates(state: &State, messages: &Messages) -> Vec<(&'static str, Value)> {
    let Some(app) = state.selected_app() else {
        return Vec::new();
    };
    let view = state.runtime_view(&app.id);
    let Some(snapshot) = &view.snapshot else {
        return Vec::new();
    };
    let tab = view.tab.min(TAB_COUNT - 1);
    let children = tab_content(&view, snapshot, tab, messages);
    let mut updates = Vec::new();
    for child in children {
        if let Some(id) = child.get("id").and_then(Value::as_str) {
            match id {
                "rt-count" => updates.push(("rt-count", child)),
                "rt-table" => updates.push(("rt-table", child)),
                "rt-overview" | "rt-info" => {}
                _ => {}
            }
        }
    }
    updates
}
