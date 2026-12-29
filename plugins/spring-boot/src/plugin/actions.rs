//! Main actions and process lifecycle shared by toolbar buttons, menus and pages.

use crate::host;
use crate::plugin::state::{ExitInfo, Phase, ProcessState, State};
use crate::plugin::{dashboard_updates, lock, render_page, watcher};
use crate::springboot::{CommandKind, Platform, effective_config, launch_spec};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use winc_plugin::Host;

pub fn handle(host: &Host, shared: &Arc<Mutex<State>>, action: &str, context: &Value) {
    match action {
        "run" => run_action(host, shared, context),
        "stop" => stop_action(host, shared, context),
        "restart" => restart_action(host, shared, context),
        "build" => build_like(host, shared, context, CommandKind::Build),
        "test" => build_like(host, shared, context, CommandKind::Test),
        _ => {}
    }
}

fn context_path(context: &Value) -> Option<PathBuf> {
    if context.get("remote").is_some_and(|value| !value.is_null()) {
        return None;
    }
    context
        .get("path")
        .and_then(Value::as_str)
        .map(PathBuf::from)
}

struct Candidate {
    id: String,
    name: String,
    detail: String,
    path: std::path::PathBuf,
}

/// Choose an application from the context path, selection, single choice or a picker.
fn choose_app(
    host: &Host,
    shared: &Arc<Mutex<State>>,
    context: &Value,
    running_only: bool,
    only_selected: bool,
) -> Option<String> {
    let path = context_path(context);
    let (candidates, selected) = {
        let state = lock(shared);
        let candidates: Vec<Candidate> = state
            .apps
            .iter()
            .filter(|app| !running_only || state.is_active(&app.id))
            .map(|app| Candidate {
                id: app.id.clone(),
                name: app.name.clone(),
                detail: format!("{} · {}", app.build.label(), app.path.to_string_lossy()),
                path: app.path.clone(),
            })
            .collect();
        (candidates, state.selected_app.clone())
    };
    if candidates.is_empty() {
        host::error(
            host,
            host.tr(if running_only {
                "actions.no_running"
            } else {
                "actions.no_apps"
            }),
        );
        return None;
    }
    if let Some(path) = path
        && let Some(found) = find_candidate_for_path(&candidates, &path)
    {
        return Some(found);
    }
    let selected_candidate =
        selected.filter(|id| candidates.iter().any(|candidate| &candidate.id == id));
    if only_selected {
        if let Some(id) = selected_candidate {
            return Some(id);
        }
        if let Some(first) = candidates.first() {
            return Some(first.id.clone());
        }
        host::error(host, host.tr("actions.no_apps"));
        return None;
    }
    if let Some(id) = selected_candidate {
        return Some(id);
    }
    if candidates.len() == 1 {
        return Some(candidates[0].id.clone());
    }
    let items: Vec<(String, String)> = candidates
        .iter()
        .map(|candidate| (candidate.name.clone(), candidate.detail.clone()))
        .collect();
    let index = host::show_pick(host, host.tr("actions.pick_app"), &items)?;
    candidates.get(index).map(|candidate| candidate.id.clone())
}

fn find_candidate_for_path(candidates: &[Candidate], path: &std::path::Path) -> Option<String> {
    candidates
        .iter()
        .filter(|candidate| path == candidate.path || path.starts_with(&candidate.path))
        .max_by_key(|candidate| candidate.path.as_os_str().len())
        .map(|candidate| candidate.id.clone())
}

fn run_action(host: &Host, shared: &Arc<Mutex<State>>, context: &Value) {
    let Some(app_id) = choose_app(host, shared, context, false, false) else {
        return;
    };
    if let Err(message) = start_app(host, shared, &app_id, true) {
        host::error(host, &message);
    }
}

fn stop_action(host: &Host, shared: &Arc<Mutex<State>>, context: &Value) {
    let Some(app_id) = choose_app(host, shared, context, true, false) else {
        return;
    };
    if let Err(message) = stop_app(host, shared, &app_id) {
        host::error(host, &message);
    }
}

fn restart_action(host: &Host, shared: &Arc<Mutex<State>>, context: &Value) {
    let Some(app_id) = choose_app(host, shared, context, false, false) else {
        return;
    };
    if let Err(message) = stop_app(host, shared, &app_id) {
        host::error(host, &message);
    }
    if let Err(message) = start_app(host, shared, &app_id, true) {
        host::error(host, &message);
    }
}

fn build_like(host: &Host, shared: &Arc<Mutex<State>>, context: &Value, kind: CommandKind) {
    let Some(app_id) = choose_app(host, shared, context, false, false) else {
        return;
    };
    if let Err(message) = launch_build(host, shared, &app_id, kind) {
        host::error(host, &message);
    }
}

/// Start an app with its active run configuration in a visible terminal.
pub fn start_app(
    host: &Host,
    shared: &Arc<Mutex<State>>,
    app_id: &str,
    show: bool,
) -> Result<(), String> {
    start_with_config(host, shared, app_id, None, show)
}

/// Start an app using a specific run configuration.
pub fn start_config(
    host: &Host,
    shared: &Arc<Mutex<State>>,
    config_id: &str,
    show: bool,
) -> Result<(), String> {
    let app_id = {
        let state = lock(shared);
        state
            .config(config_id)
            .map(|config| config.service_id.clone())
            .ok_or_else(|| host.tr("config.error.missing").to_owned())?
    };
    start_with_config(host, shared, &app_id, Some(config_id), show)
}

fn start_with_config(
    host: &Host,
    shared: &Arc<Mutex<State>>,
    app_id: &str,
    config_id: Option<&str>,
    show: bool,
) -> Result<(), String> {
    let (app, settings, profiles, args, vm, config_name, jre) = {
        let state = lock(shared);
        let Some(app) = state.app(app_id).cloned() else {
            return Err(host.tr("actions.app_missing").to_owned());
        };
        if state.is_active(app_id) {
            return Err(host
                .messages()
                .format("actions.already_running", &[("name", &app.name)]));
        }
        let config = config_id
            .and_then(|id| state.config(id))
            .filter(|config| config.service_id == app_id)
            .or_else(|| {
                state
                    .active_config_id(app_id)
                    .and_then(|id| state.config(&id))
            });
        let options = config
            .map(|config| config.options.clone())
            .unwrap_or_else(|| state.run_options(app_id));
        let config_name = config
            .map(|config| config.display_name(&app.name).to_owned())
            .unwrap_or_else(|| app.name.clone());
        let (profiles, args, vm) = crate::springboot::prepare_run_options_with_vm(
            &state.settings,
            &options.selected_profiles,
            &options.extra_profiles,
            &options.args,
            &options.vm_options,
        )
        .map_err(|error| error.message(host.messages()))?;
        (
            app,
            state.settings.clone(),
            profiles,
            args,
            vm,
            config_name,
            options.jre,
        )
    };
    let spec = crate::springboot::launch_spec_with_vm(
        &app,
        &settings,
        &profiles,
        &args,
        &vm,
        CommandKind::Run,
        Platform::current(),
    );
    let title = host
        .messages()
        .format("terminal.run_title", &[("name", &config_name)]);
    let mut env = spec.env.clone();
    if !jre.trim().is_empty() {
        let jdk = std::path::Path::new(jre.trim());
        env.insert("JAVA_HOME".to_owned(), jdk.to_string_lossy().to_string());
        if let Some(existing) = env
            .get("PATH")
            .cloned()
            .or_else(|| std::env::var("PATH").ok())
        {
            let sep = if cfg!(windows) { ';' } else { ':' };
            let bin_dir = jdk.join("bin").to_string_lossy().to_string();
            env.insert("PATH".to_owned(), format!("{bin_dir}{sep}{existing}"));
        }
    }
    let terminal_id = host::open_terminal(host, &spec.argv, &spec.cwd, &env, &title, show, true)
        .map_err(|detail| {
            host.messages()
                .format("actions.error.terminal", &[("detail", &detail)])
        })?;
    let effective = effective_config(&app.config_data, &profiles, &args);
    let stop_flag = Arc::new(AtomicBool::new(false));
    let generation = {
        let mut state = lock(shared);
        state.process_generation += 1;
        let generation = state.process_generation;
        state.processes.insert(
            app_id.to_owned(),
            ProcessState {
                terminal_id,
                generation,
                phase: Phase::Starting,
                port: effective.app_port,
                app_url: effective.app_url.clone(),
                context_path: effective.context_path.clone(),
                log_tail: String::new(),
                exit: None,
                failure: None,
                stopped: false,
                stop_flag: stop_flag.clone(),
                launched_at: Instant::now(),
            },
        );
        generation
    };
    watcher::spawn(
        host.clone(),
        shared.clone(),
        app_id.to_owned(),
        terminal_id,
        generation,
        stop_flag,
    );
    render_page(host, shared, "dashboard");
    render_page(host, shared, "runtime");
    Ok(())
}

/// Stop the tracked process of an app. Succeeds when nothing is running.
pub fn stop_app(host: &Host, shared: &Arc<Mutex<State>>, app_id: &str) -> Result<(), String> {
    let active = {
        let state = lock(shared);
        state
            .processes
            .get(app_id)
            .filter(|process| process.active())
            .map(|process| (process.terminal_id, process.generation))
    };
    let Some((terminal_id, generation)) = active else {
        return Ok(());
    };
    // The terminal may already be closed; the state update below still records the stop.
    let _ = host::kill_terminal(host, terminal_id);
    {
        let mut state = lock(shared);
        if let Some(process) = state.processes.get_mut(app_id)
            && process.generation == generation
        {
            process.stopped = true;
            process.stop_flag.store(true, Ordering::Relaxed);
            process.phase = Phase::Stopped;
            process.exit = None;
            process.failure = None;
        }
    }
    render_page(host, shared, "dashboard");
    dashboard_updates(host, shared);
    render_page(host, shared, "runtime");
    Ok(())
}

pub fn launch_build(
    host: &Host,
    shared: &Arc<Mutex<State>>,
    app_id: &str,
    kind: CommandKind,
) -> Result<(), String> {
    let (app, settings) = {
        let state = lock(shared);
        let Some(app) = state.app(app_id).cloned() else {
            return Err(host.tr("actions.app_missing").to_owned());
        };
        (app, state.settings.clone())
    };
    let spec = launch_spec(&app, &settings, &[], &[], kind, Platform::current());
    let key = match (kind, app.build) {
        (CommandKind::Build, _) => "terminal.build_title",
        (CommandKind::Test, _) => "terminal.test_title",
        _ => "terminal.run_title",
    };
    let _ = app.build;
    let title = host.messages().format(key, &[("name", &app.name)]);
    host::open_terminal(host, &spec.argv, &spec.cwd, &spec.env, &title, true, true)
        .map(|_| ())
        .map_err(|detail| {
            host.messages()
                .format("actions.error.terminal", &[("detail", &detail)])
        })
}

/// Mark a process whose terminal exited, called from `winc/terminalExited`.
pub fn on_terminal_exited(shared: &Arc<Mutex<State>>, params: &Value) -> bool {
    let Some(terminal_id) = params.get("id").and_then(Value::as_u64) else {
        return false;
    };
    let exit = ExitInfo {
        code: params.get("code").and_then(Value::as_i64),
        signal: params
            .get("signal")
            .and_then(Value::as_str)
            .map(str::to_owned),
    };
    let mut state = lock(shared);
    let mut changed = false;
    for process in state.processes.values_mut() {
        if process.terminal_id != terminal_id {
            continue;
        }
        if process.stopped {
            process.phase = Phase::Stopped;
        } else if process.phase != Phase::Failed {
            process.phase = if exit.code == Some(0) {
                Phase::Exited
            } else {
                Phase::Failed
            };
        }
        process.exit = Some(exit.clone());
        process.stop_flag.store(true, Ordering::Relaxed);
        changed = true;
    }
    changed
}
