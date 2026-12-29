//! Event handling and background jobs for the New Spring Boot Project page.

use crate::host;
use crate::initializr::{
    download_starter, download_url, explore_url, extract_starter, fetch_metadata, request_params,
};
use crate::plugin::state::{InitStatus, State};
use crate::plugin::{lock, render_page};
use crate::ui;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use winc_plugin::Host;

pub fn on_opened(host: &Host, shared: &Arc<Mutex<State>>) {
    let should_fetch = {
        let state = lock(shared);
        state.initializr.metadata.is_none()
            && !state.initializr.loading_metadata
            && state.initializr.metadata_error.is_none()
    };
    if should_fetch {
        fetch(host, shared);
    } else {
        render_page(host, shared, "initializr");
    }
}

pub fn handle(host: &Host, shared: &Arc<Mutex<State>>, method: &str, params: &Value) {
    let id = params.get("id").and_then(Value::as_str).unwrap_or_default();
    match (method, id) {
        ("winc/click", "init-load" | "init-retry") => fetch(host, shared),
        ("winc/click", "init-generate") => generate(host, shared),
        ("winc/click", "init-open") => open_generated(host, shared),
        ("winc/click", "init-explore") => open_browser(host, shared, true),
        ("winc/click", "init-download") => open_browser(host, shared, false),
        ("winc/click", "init-reset") => {
            {
                let mut state = lock(shared);
                let workspace = state.workspace.clone();
                state.initializr.form.reset(workspace.as_deref());
                state.initializr.deps.clear();
                state.initializr.category = 0;
                state.initializr.status = None;
                state.initializr.last_generated = None;
                state.initializr.generating = false;
                state.initializr.gen_generation += 1;
            }
            render_page(host, shared, "initializr");
        }
        ("winc/change", "init-build") => select_choice(host, shared, params, |state, index| {
            if let Some(choice) =
                crate::initializr::type_choices(state.initializr.metadata.as_ref()).get(index)
            {
                state.initializr.form.type_id = choice.id.clone();
            }
        }),
        ("winc/change", "init-java") => select_choice(host, shared, params, |state, index| {
            let current = state.initializr.form.java_version.clone();
            if let Some(choice) =
                crate::initializr::java_choices(state.initializr.metadata.as_ref(), &current)
                    .get(index)
            {
                state.initializr.form.java_version = choice.id.clone();
            }
        }),
        ("winc/change", "init-packaging") => select_choice(host, shared, params, |state, index| {
            if let Some(choice) =
                crate::initializr::packaging_choices(state.initializr.metadata.as_ref()).get(index)
            {
                state.initializr.form.packaging = choice.id.clone();
            }
        }),
        ("winc/change", "init-boot") => select_choice(host, shared, params, |state, index| {
            let value = if index == 0 {
                String::new()
            } else {
                state
                    .initializr
                    .metadata
                    .as_ref()
                    .and_then(|metadata| metadata.boot_versions.get(index - 1))
                    .map(|choice| choice.id.clone())
                    .unwrap_or_default()
            };
            state.initializr.form.boot_version = value;
        }),
        ("winc/change", "init-category") => select_choice(host, shared, params, |state, index| {
            let count = state
                .initializr
                .metadata
                .as_ref()
                .map(|metadata| metadata.categories.len())
                .unwrap_or(0);
            if count > 0 {
                state.initializr.category = index.min(count - 1);
            }
        }),
        ("winc/change", "init-deps") => {
            let selected: Vec<usize> = params
                .get("value")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_u64)
                        .map(|value| value as usize)
                        .collect()
                })
                .unwrap_or_default();
            {
                let mut state = lock(shared);
                let category = {
                    let metadata = state.initializr.metadata.clone();
                    let index = state.initializr.category;
                    metadata.and_then(|metadata| metadata.categories.get(index).cloned())
                };
                if let Some(category) = category {
                    let deps = &category.dependencies;
                    for dependency in deps.iter().take(100) {
                        state.initializr.deps.remove(&dependency.id);
                    }
                    for index in selected {
                        if let Some(dependency) = deps.get(index) {
                            state.initializr.deps.insert(dependency.id.clone());
                        }
                    }
                }
            }
            render_page(host, shared, "initializr");
        }
        ("winc/change", "init-newwindow") => {
            if let Some(value) = params.get("value").and_then(Value::as_bool) {
                lock(shared).initializr.form.open_new_window = value;
            }
        }
        ("winc/input" | "winc/submit", _) => {
            let value = params
                .get("value")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let changed = {
                let mut state = lock(shared);
                match id {
                    "init-group" => {
                        state.initializr.form.group = value.to_owned();
                        true
                    }
                    "init-artifact" => {
                        state.initializr.form.artifact = value.to_owned();
                        true
                    }
                    "init-name" => {
                        state.initializr.form.name = value.to_owned();
                        true
                    }
                    "init-package" => {
                        state.initializr.form.package = value.to_owned();
                        true
                    }
                    "init-description" => {
                        state.initializr.form.description = value.to_owned();
                        true
                    }
                    "init-dest" => {
                        state.initializr.form.set_parent_folder(value);
                        true
                    }
                    "init-dep-ids" => {
                        state.initializr.deps = value
                            .split(',')
                            .map(str::trim)
                            .filter(|item| !item.is_empty())
                            .map(str::to_owned)
                            .collect();
                        true
                    }
                    _ => false,
                }
            };
            if !changed {
                return;
            }
            if method == "winc/submit" {
                render_page(host, shared, "initializr");
            } else {
                let node = {
                    let state = lock(shared);
                    ui::initializr::preview_node(&state, host.messages())
                };
                let open = lock(shared).page_open("initializr");
                if open {
                    host.notify(
                        "winc/update",
                        json!({"page": "initializr", "id": "init-url-preview", "node": node}),
                    );
                }
            }
        }
        _ => {}
    }
}

fn select_choice(
    host: &Host,
    shared: &Arc<Mutex<State>>,
    params: &Value,
    update: impl FnOnce(&mut State, usize),
) {
    let Some(index) = params.get("value").and_then(Value::as_u64) else {
        return;
    };
    {
        let mut state = lock(shared);
        update(&mut state, index as usize);
    }
    render_page(host, shared, "initializr");
}

fn set_status_error(host: &Host, shared: &Arc<Mutex<State>>, error: impl ToString) {
    {
        let mut state = lock(shared);
        state.initializr.status = Some(InitStatus {
            text: error.to_string(),
            error: true,
        });
    }
    render_page(host, shared, "initializr");
}

/// Load Spring Initializr metadata in the background.
pub fn fetch(host: &Host, shared: &Arc<Mutex<State>>) {
    let (base_url, generation) = {
        let mut state = lock(shared);
        if state.initializr.loading_metadata {
            return;
        }
        state.initializr.loading_metadata = true;
        state.initializr.metadata_error = None;
        state.initializr.meta_generation += 1;
        (
            state.settings.initializr_url.clone(),
            state.initializr.meta_generation,
        )
    };
    render_page(host, shared, "initializr");
    let thread_host = host.clone();
    let thread_shared = shared.clone();
    let spawned = std::thread::Builder::new()
        .name("spring-boot-initializr-meta".to_owned())
        .spawn(move || {
            let result = fetch_metadata(&base_url);
            let current = {
                let mut state = lock(&thread_shared);
                if state.initializr.meta_generation != generation {
                    false
                } else {
                    state.initializr.loading_metadata = false;
                    match result {
                        Ok(metadata) => {
                            state.initializr.metadata_error = None;
                            if state.initializr.metadata.is_none() {
                                if state.initializr.form.type_id == "maven-project" {
                                    state.initializr.form.type_id = metadata.default_type.clone();
                                }
                                if state.initializr.form.java_version == "17" {
                                    state.initializr.form.java_version =
                                        metadata.default_java.clone();
                                }
                            }
                            if !metadata
                                .types
                                .iter()
                                .any(|choice| choice.id == state.initializr.form.type_id)
                            {
                                state.initializr.form.type_id = metadata.default_type.clone();
                            }
                            if !metadata.java_versions.is_empty()
                                && !metadata
                                    .java_versions
                                    .iter()
                                    .any(|choice| choice.id == state.initializr.form.java_version)
                            {
                                state.initializr.form.java_version = metadata.default_java.clone();
                            }
                            if !metadata.packagings.is_empty()
                                && !metadata
                                    .packagings
                                    .iter()
                                    .any(|choice| choice.id == state.initializr.form.packaging)
                            {
                                state.initializr.form.packaging = metadata.packagings[0].id.clone();
                            }
                            state.initializr.metadata = Some(metadata);
                        }
                        Err(error) => {
                            state.initializr.metadata_error = Some(error);
                        }
                    }
                    true
                }
            };
            if current {
                render_page(&thread_host, &thread_shared, "initializr");
            }
        });
    if spawned.is_err() {
        let mut state = lock(shared);
        if state.initializr.meta_generation == generation {
            state.initializr.loading_metadata = false;
            state.initializr.metadata_error = Some(crate::initializr::InitError::Http(
                "could not start metadata thread".to_owned(),
            ));
        }
        drop(state);
        render_page(host, shared, "initializr");
    }
}

fn generate(host: &Host, shared: &Arc<Mutex<State>>) {
    let prepared = {
        let state = lock(shared);
        if state.initializr.generating {
            return;
        }
        state.initializr.form.validated_parent().and_then(|parent| {
            let params = request_params(&state.initializr.form, &state.initializr.deps)?;
            let url = download_url(&state.settings.initializr_url, &params)?;
            Ok((
                url,
                parent,
                state.initializr.form.artifact.trim().to_owned(),
            ))
        })
    };
    let (url, parent, artifact) = match prepared {
        Ok(prepared) => prepared,
        Err(error) => {
            set_status_error(host, shared, error.message(host.messages()));
            return;
        }
    };
    let generation = {
        let mut state = lock(shared);
        state.initializr.generating = true;
        state.initializr.gen_generation += 1;
        state.initializr.last_generated = None;
        state.initializr.status = Some(InitStatus {
            text: ui::tr(host.messages(), "initializr.status.generating"),
            error: false,
        });
        state.initializr.gen_generation
    };
    render_page(host, shared, "initializr");
    let thread_host = host.clone();
    let thread_shared = shared.clone();
    let spawned = std::thread::Builder::new()
        .name("spring-boot-initializr-gen".to_owned())
        .spawn(move || {
            let result = download_starter(&url)
                .and_then(|bytes| extract_starter(&bytes, &parent, &artifact));
            let (current, message, failed) = {
                let mut state = lock(&thread_shared);
                if state.initializr.gen_generation != generation {
                    (false, String::new(), false)
                } else {
                    state.initializr.generating = false;
                    match result {
                        Ok(generated) => {
                            state.initializr.last_generated = Some(generated.target.clone());
                            let text = thread_host.messages().format(
                                "initializr.status.generated",
                                &[
                                    ("files", &generated.files.to_string()),
                                    ("path", &generated.target.to_string_lossy()),
                                ],
                            );
                            state.initializr.status = Some(InitStatus {
                                text: text.clone(),
                                error: false,
                            });
                            (true, text, false)
                        }
                        Err(error) => {
                            let text = error.message(thread_host.messages());
                            state.initializr.status = Some(InitStatus {
                                text: text.clone(),
                                error: true,
                            });
                            (true, text, true)
                        }
                    }
                }
            };
            if current {
                render_page(&thread_host, &thread_shared, "initializr");
                if failed {
                    host::error(&thread_host, &message);
                } else {
                    host::info(&thread_host, &message);
                }
            }
        });
    if spawned.is_err() {
        let mut state = lock(shared);
        if state.initializr.gen_generation == generation {
            state.initializr.generating = false;
            state.initializr.status = Some(InitStatus {
                text: host.tr("actions.error.thread").to_owned(),
                error: true,
            });
        }
        drop(state);
        render_page(host, shared, "initializr");
    }
}

fn open_generated(host: &Host, shared: &Arc<Mutex<State>>) {
    let (path, new_window) = {
        let state = lock(shared);
        (
            state.initializr.last_generated.clone(),
            state.initializr.form.open_new_window,
        )
    };
    let Some(path) = path else {
        host::error(host, host.tr("initializr.error.missing_folder"));
        return;
    };
    if !path.is_dir() {
        host::error(host, host.tr("initializr.error.missing_folder"));
        return;
    }
    if let Err(detail) = host::open_folder(host, &path, new_window) {
        host::error(
            host,
            &host
                .messages()
                .format("actions.error.open_folder", &[("detail", &detail)]),
        );
    }
}

fn open_browser(host: &Host, shared: &Arc<Mutex<State>>, explore: bool) {
    let result = {
        let state = lock(shared);
        request_params(&state.initializr.form, &state.initializr.deps).and_then(|params| {
            if explore {
                explore_url(&state.settings.initializr_url, &params)
            } else {
                download_url(&state.settings.initializr_url, &params)
            }
        })
    };
    match result {
        Ok(url) => {
            if let Err(detail) = host::open_url(host, &url) {
                host::error(
                    host,
                    &host
                        .messages()
                        .format("actions.error.url", &[("detail", &detail)]),
                );
            }
        }
        Err(error) => set_status_error(host, shared, error.message(host.messages())),
    }
}
