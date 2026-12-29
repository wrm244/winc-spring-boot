//! IDEA-style Run Configuration form, rendered per editor tab through a backing
//! `.springrun` file page so multiple services can have independent config tabs.

use crate::host;
use crate::plugin::state::{RunConfiguration, State};
use crate::plugin::{actions, lock, render_page};
use crate::ui;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use winc_plugin::Host;

/// Opens (or focuses) an editor tab for `config_id` via `winc/openFile` on its
/// `.springrun` descriptor. `winc/showPage` is not supported by Winc 0.4.0.
pub fn open_config_tab(host: &Host, shared: &Arc<Mutex<State>>, config_id: &str) {
    let path = {
        let mut state = lock(shared);
        if state.config(config_id).is_none() {
            drop(state);
            host::error(host, host.tr("config.error.missing"));
            return;
        }
        state.select_config(config_id);
        state.open_draft(config_id);
        state.config_file_path(config_id)
    };
    host::open_config_tab_file(host, &path);
    let open_tabs = open_runconfig_tabs(shared);
    for tab in open_tabs {
        let matches = lock(shared)
            .tab_configs
            .get(&tab)
            .is_some_and(|id| id == config_id);
        if matches {
            render_config_tab(host, shared, tab, config_id);
            return;
        }
    }
}

/// Associates an opened `runconfig` page tab with its configuration and renders it.
pub fn on_page_opened(host: &Host, shared: &Arc<Mutex<State>>, tab: u64, path: Option<&str>) {
    let (config_id, title) = {
        let mut state = lock(shared);
        state.record_page_opened("runconfig", tab);
        let from_file = path.and_then(|raw| lookup_config_for_path(&mut state, raw));
        let from_tab = state.tab_configs.get(&tab).cloned();
        let fallback = state.selected_config.clone();
        let config_id = from_file.or(from_tab).or(fallback);
        let Some(config_id) = config_id.filter(|id| state.config(id).is_some()) else {
            return;
        };
        state.tab_configs.insert(tab, config_id.clone());
        state.select_config(&config_id);
        // Reopened page tabs always start from persisted configuration values.
        state.discard_draft(&config_id);
        state.open_draft(&config_id);
        let title =
            display_title(&state, &config_id).unwrap_or_else(|| tr(host, "page.runconfig.title"));
        (config_id, title)
    };
    render_config_tab(host, shared, tab, &config_id);
    host::set_page_title(host, "runconfig", tab, &title);
}

/// Re-renders every open `runconfig` tab with its own configuration.
pub fn render_all_tabs(host: &Host, shared: &Arc<Mutex<State>>) {
    for tab in open_runconfig_tabs(shared) {
        let config_id = {
            let mut state = lock(shared);
            let Some(id) = state.config_for_tab(Some(tab)) else {
                continue;
            };
            if state.config(&id).is_none() {
                continue;
            }
            state.tab_configs.insert(tab, id.clone());
            state.open_draft(&id);
            id
        };
        render_config_tab(host, shared, tab, &config_id);
    }
}

fn open_runconfig_tabs(shared: &Arc<Mutex<State>>) -> Vec<u64> {
    let state = lock(shared);
    let mut tabs: Vec<u64> = state
        .open_pages
        .get("runconfig")
        .map(|set| set.iter().copied().collect())
        .unwrap_or_default();
    tabs.sort_unstable();
    tabs
}

fn lookup_config_for_path(state: &mut State, raw_path: &str) -> Option<String> {
    if let Some(existing) = state.file_configs.get(raw_path) {
        return Some(existing.clone());
    }
    if let Ok(canonical) = std::fs::canonicalize(raw_path) {
        let canonical_text = canonical.to_string_lossy().to_string();
        if let Some(existing) = state.file_configs.get(&canonical_text) {
            return Some(existing.clone());
        }
    }
    let body = std::fs::read_to_string(raw_path).ok()?;
    let value: Value = serde_json::from_str(&body).ok()?;
    let config_id = value.get("configId")?.as_str()?.to_owned();
    state
        .file_configs
        .insert(raw_path.to_owned(), config_id.clone());
    Some(config_id)
}

pub fn handle(host: &Host, shared: &Arc<Mutex<State>>, method: &str, params: &Value) {
    let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
    let tab = params.get("tab").and_then(Value::as_u64);

    if method == "winc/click" && id == "cfg-tree" {
        let item = params.get("item").and_then(Value::as_str);
        if let Some(item) = item.filter(|item| !item.starts_with("group:"))
            && lock(shared).config(item).is_some()
        {
            switch_tab_config(host, shared, tab, item);
        }
        return;
    }

    if method == "winc/change" && (id == "cfg-side-list" || id == "cfg-selector") {
        if let Some(index) = params.get("value").and_then(Value::as_u64) {
            let chosen = lock(shared)
                .ordered_configs()
                .get(index as usize)
                .map(|config| config.id.clone());
            if let Some(next_id) = chosen {
                switch_tab_config(host, shared, tab, &next_id);
            }
        }
        return;
    }

    match (method, id) {
        ("winc/click", "cfg-add") => {
            add_custom_for_current(host, shared, tab);
            return;
        }
        ("winc/click", "cfg-reset") => {
            if let Some(config_id) = target_config_id(shared, tab) {
                {
                    let mut state = lock(shared);
                    state.reset_config(&config_id);
                    state.discard_draft(&config_id);
                    state.open_draft(&config_id);
                }
                render_after_change(host, shared, tab, &config_id);
            }
            return;
        }
        ("winc/click", "cfg-delete") => {
            if let Some(config_id) = target_config_id(shared, tab) {
                let removed = lock(shared).remove_config(&config_id);
                if removed {
                    let next_id = lock(shared)
                        .selected_configuration()
                        .map(|config| config.id.clone());
                    match (tab, next_id) {
                        (Some(tab_id), Some(next_id)) => {
                            switch_tab_config(host, shared, Some(tab_id), &next_id);
                        }
                        _ => render_all_tabs(host, shared),
                    }
                    render_page(host, shared, "dashboard");
                } else {
                    host::error(host, host.tr("config.error.default_delete"));
                }
            }
            return;
        }
        ("winc/click", "cfg-apply") => {
            if let Some(config_id) = target_config_id(shared, tab)
                && commit_and_persist(host, shared, &config_id)
            {
                host::info(host, host.tr("config.applied"));
                render_after_change(host, shared, tab, &config_id);
            }
            return;
        }
        ("winc/click", "cfg-ok") => {
            if let Some(config_id) = target_config_id(shared, tab)
                && commit_and_persist(host, shared, &config_id)
            {
                host::info(host, host.tr("config.saved"));
                render_after_change(host, shared, tab, &config_id);
            }
            return;
        }
        ("winc/click", "cfg-cancel") => {
            if let Some(config_id) = target_config_id(shared, tab) {
                {
                    let mut state = lock(shared);
                    state.discard_draft(&config_id);
                    state.open_draft(&config_id);
                }
                render_after_change(host, shared, tab, &config_id);
            }
            return;
        }
        ("winc/click", "cfg-run") => {
            if let Some(config_id) = target_config_id(shared, tab) {
                commit_and_persist(host, shared, &config_id);
                if let Err(message) = actions::start_config(host, shared, &config_id, true) {
                    host::error(host, &message);
                }
                render_after_change(host, shared, tab, &config_id);
            }
            return;
        }
        ("winc/click", "cfg-stop") => {
            if let Some(config_id) = target_config_id(shared, tab) {
                let app_id = lock(shared)
                    .config(&config_id)
                    .map(|config| config.service_id.clone());
                if let Some(app_id) = app_id
                    && let Err(message) = actions::stop_app(host, shared, &app_id)
                {
                    host::error(host, &message);
                }
                render_after_change(host, shared, tab, &config_id);
            }
            return;
        }
        _ => {}
    }

    // Field edits mutate only the draft until 应用 / 确定.
    let Some(config_id) = target_config_id(shared, tab) else {
        return;
    };
    {
        let mut state = lock(shared);
        state.open_draft(&config_id);
        let current_service = state
            .config(&config_id)
            .map(|config| config.service_id.clone())
            .unwrap_or_default();
        let app_profiles = state
            .app(&current_service)
            .map(|app| app.profiles.clone())
            .unwrap_or_default();
        let service_choices: Vec<String> = state.apps.iter().map(|app| app.id.clone()).collect();
        let Some(draft) = state.draft_mut(&config_id) else {
            return;
        };
        match (method, id) {
            ("winc/input" | "winc/submit", "cfg-name") => draft.name = value_text(params),
            ("winc/input" | "winc/submit", "cfg-extra-profiles")
            | ("winc/input" | "winc/submit", "cfg-profiles") => {
                draft.options.set_active_profiles_text(&value_text(params));
            }
            ("winc/input" | "winc/submit", "cfg-vm") => {
                draft.options.vm_options = value_text(params)
            }
            ("winc/input" | "winc/submit", "cfg-args") => draft.options.args = value_text(params),
            ("winc/change", "cfg-share") => {
                draft.options.store_in_project = params
                    .get("value")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            }
            ("winc/change", "cfg-on-update") => {
                if let Some(index) = params.get("value").and_then(Value::as_u64)
                    && let Some(value) = ui::runconfig::ON_UPDATE_VALUES.get(index as usize)
                {
                    draft.options.on_update = (*value).to_owned();
                }
            }
            ("winc/change", "cfg-on-defocus") => {
                if let Some(index) = params.get("value").and_then(Value::as_u64)
                    && let Some(value) = ui::runconfig::ON_DEFOCUS_VALUES.get(index as usize)
                {
                    draft.options.on_defocus = (*value).to_owned();
                }
            }
            ("winc/change", "cfg-jre") => {
                if let Some(index) = params.get("value").and_then(Value::as_u64) {
                    let labels = ui::runconfig::jre_options(host.messages());
                    if index == 0 {
                        draft.options.jre.clear();
                    } else if let Some(path) = labels.get(index as usize) {
                        draft.options.jre = path.clone();
                    }
                }
            }
            ("winc/change", "cfg-service") => {
                if draft.is_default {
                    return;
                }
                if let Some(index) = params.get("value").and_then(Value::as_u64)
                    && let Some(service_id) = service_choices.get(index as usize)
                {
                    draft.service_id = service_id.clone();
                }
            }
            ("winc/change", "cfg-profiles-multi") => {
                let selected: Vec<String> = params
                    .get("value")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(Value::as_u64)
                            .filter_map(|idx| app_profiles.get(idx as usize).cloned())
                            .collect()
                    })
                    .unwrap_or_default();
                draft.options.selected_profiles = selected;
            }
            _ => return,
        }
    }

    update_draft_preview(host, shared, tab, &config_id);
}

fn switch_tab_config(host: &Host, shared: &Arc<Mutex<State>>, tab: Option<u64>, config_id: &str) {
    let title = {
        let mut state = lock(shared);
        state.select_config(config_id);
        state.open_draft(config_id);
        if let Some(tab_id) = tab {
            state.tab_configs.insert(tab_id, config_id.to_owned());
        }
        display_title(&state, config_id)
    };
    match tab {
        Some(tab_id) => {
            render_config_tab(host, shared, tab_id, config_id);
            if let Some(title) = title {
                host::set_page_title(host, "runconfig", tab_id, &title);
            }
        }
        None => render_all_tabs(host, shared),
    }
    render_page(host, shared, "dashboard");
}

fn target_config_id(shared: &Arc<Mutex<State>>, tab: Option<u64>) -> Option<String> {
    let state = lock(shared);
    state
        .config_for_tab(tab)
        .filter(|id| state.config(id).is_some())
}

fn value_text(params: &Value) -> String {
    let value = params.get("value").unwrap_or(&Value::Null);
    value
        .as_str()
        .or_else(|| value.get("text").and_then(Value::as_str))
        .unwrap_or_default()
        .to_owned()
}

fn display_title(state: &State, config_id: &str) -> Option<String> {
    let config = state.config(config_id)?;
    let app_name = state.app(&config.service_id).map(|app| app.name.as_str())?;
    Some(config.display_name(app_name).to_owned())
}

fn update_draft_preview(
    host: &Host,
    shared: &Arc<Mutex<State>>,
    tab: Option<u64>,
    config_id: &str,
) {
    let preview = {
        let state = lock(shared);
        let Some(draft) = state
            .drafts
            .get(config_id)
            .or_else(|| state.config(config_id))
        else {
            return;
        };
        let Some(app) = state.app(&draft.service_id) else {
            return;
        };
        ui::runconfig::preview_node_for_options(
            app,
            &state.settings,
            &draft.options,
            "cfg-preview",
            host.messages(),
        )
    };
    let mut params = json!({
        "page": "runconfig",
        "id": "cfg-preview",
        "node": preview,
    });
    if let Some(tab_id) = tab {
        params["tab"] = Value::from(tab_id);
    }
    host.notify("winc/update", params);
}

fn commit_and_persist(host: &Host, shared: &Arc<Mutex<State>>, config_id: &str) -> bool {
    let saved_config = {
        let mut state = lock(shared);
        if !state.commit_draft(config_id) {
            return false;
        }
        state.config(config_id).cloned()
    };
    let Some(config) = saved_config else {
        return false;
    };
    if config.options.store_in_project {
        write_project_config_file(host, shared, &config);
    }
    render_page(host, shared, "dashboard");
    true
}

fn write_project_config_file(host: &Host, shared: &Arc<Mutex<State>>, config: &RunConfiguration) {
    let dir = {
        let state = lock(shared);
        state
            .workspace
            .clone()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join(".winc")
            .join("run-configurations")
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let safe_name: String = config
        .display_name(&config.name)
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                ch
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    let payload = json!({
        "serviceId": config.service_id,
        "name": config.name,
        "vmOptions": config.options.vm_options,
        "args": config.options.args,
        "profiles": config.options.active_profiles_text(),
        "onUpdate": config.options.on_update,
        "onDefocus": config.options.on_defocus,
        "jre": config.options.jre,
    });
    if std::fs::write(dir.join(format!("{safe_name}.json")), payload.to_string()).is_err() {
        host::error(host, host.tr("config.error.save_project"));
    }
}

fn render_after_change(host: &Host, shared: &Arc<Mutex<State>>, tab: Option<u64>, config_id: &str) {
    match tab {
        Some(tab_id) => render_config_tab(host, shared, tab_id, config_id),
        None => render_all_tabs(host, shared),
    }
    render_page(host, shared, "dashboard");
}

fn render_config_tab(host: &Host, shared: &Arc<Mutex<State>>, tab: u64, config_id: &str) {
    let nodes = {
        let state = lock(shared);
        if !state.page_open("runconfig") {
            return;
        }
        ui::runconfig::render_for_config(&state, config_id, host.messages())
    };
    host.notify(
        "winc/render",
        json!({ "page": "runconfig", "tab": tab, "nodes": nodes }),
    );
}

pub fn add_custom_for_selected(host: &Host, shared: &Arc<Mutex<State>>) {
    add_custom_for_current(host, shared, None);
}

/// Adds a custom configuration for the current service and selects it in place:
/// inside the Services list it appears in that list directly; inside a Run
/// Configuration tab it appears in the left list and shows on the right without
/// opening a new tab.
fn add_custom_for_current(host: &Host, shared: &Arc<Mutex<State>>, tab: Option<u64>) {
    let custom_tag = host.tr("config.custom_tag");
    let added = {
        let mut state = lock(shared);
        let current_service = tab
            .and_then(|tab_id| state.tab_configs.get(&tab_id))
            .and_then(|config_id| state.config(config_id))
            .map(|config| config.service_id.clone());
        let service_id = current_service.or_else(|| {
            state
                .selected_app()
                .map(|app| app.id.clone())
                .or_else(|| state.apps.first().map(|app| app.id.clone()))
        });
        match service_id {
            None => None,
            Some(service_id) => {
                let app_name = state
                    .app(&service_id)
                    .map(|app| app.name.clone())
                    .unwrap_or_else(|| host.tr("config.new_name").to_owned());
                let base = format!("{app_name} ({custom_tag})");
                let mut candidate = base.clone();
                let mut suffix = 2;
                while state.configs.iter().any(|config| config.name == candidate) {
                    candidate = format!("{base} {suffix}");
                    suffix += 1;
                }
                let id = state.add_custom_config(&service_id, &candidate);
                if let Some(ref config_id) = id {
                    state.open_draft(config_id);
                    if let Some(tab_id) = tab {
                        state.tab_configs.insert(tab_id, config_id.clone());
                    }
                }
                id
            }
        }
    };
    let Some(config_id) = added else {
        host::error(host, host.tr("actions.no_apps"));
        return;
    };
    if let Some(tab_id) = tab {
        render_config_tab(host, shared, tab_id, &config_id);
        if let Some(title) = {
            let state = lock(shared);
            display_title(&state, &config_id)
        } {
            host::set_page_title(host, "runconfig", tab_id, &title);
        }
    }
    render_page(host, shared, "dashboard");
}

fn tr(host: &Host, key: &str) -> String {
    host.tr(key).to_owned()
}
