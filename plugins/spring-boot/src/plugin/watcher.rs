//! Background polling of plugin-owned terminals to track startup, port and exit.

use crate::host;
use crate::plugin::state::{ExitInfo, Phase, ProcessState, State};
use crate::plugin::{dashboard_updates, lock};
use crate::springboot::{analyze_output, tail};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use winc_plugin::Host;

const POLL_INTERVAL: Duration = Duration::from_millis(900);
const INITIAL_DELAY: Duration = Duration::from_millis(400);
const OUTPUT_LIMIT: usize = 32 * 1024;
const LOG_TAIL_CHARS: usize = 3000;

pub fn spawn(
    host: Host,
    shared: Arc<Mutex<State>>,
    app_id: String,
    terminal_id: u64,
    generation: u64,
    stop: Arc<AtomicBool>,
) {
    let spawned = std::thread::Builder::new()
        .name(format!("spring-boot-watch-{terminal_id}"))
        .spawn(move || watch(host, shared, app_id, terminal_id, generation, stop));
    if spawned.is_err() {
        // Without the watcher the process still runs; its status becomes known when the
        // terminal exit notification arrives.
    }
}

fn watch(
    host: Host,
    shared: Arc<Mutex<State>>,
    app_id: String,
    terminal_id: u64,
    generation: u64,
    stop: Arc<AtomicBool>,
) {
    std::thread::sleep(INITIAL_DELAY);
    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match host::terminal_output(&host, terminal_id, OUTPUT_LIMIT) {
            Ok(snapshot) => {
                let output = snapshot
                    .get("output")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let exit = snapshot.get("exitStatus").filter(|value| value.is_object());
                let (changed, finished) =
                    apply_poll(&shared, &app_id, terminal_id, generation, output, exit);
                if changed {
                    dashboard_updates(&host, &shared);
                }
                if finished {
                    break;
                }
            }
            Err(_) => {
                if apply_closed(&shared, &app_id, terminal_id, generation) {
                    dashboard_updates(&host, &shared);
                }
                break;
            }
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn apply_poll(
    shared: &Arc<Mutex<State>>,
    app_id: &str,
    terminal_id: u64,
    generation: u64,
    output: &str,
    exit: Option<&Value>,
) -> (bool, bool) {
    let mut state = lock(shared);
    let Some(process) = state.processes.get_mut(app_id) else {
        return (false, true);
    };
    if process.terminal_id != terminal_id || process.generation != generation {
        return (false, true);
    }
    let mut changed = false;
    let analysis = analyze_output(output);
    let new_tail = tail(output, LOG_TAIL_CHARS);
    if new_tail != process.log_tail {
        process.log_tail = new_tail;
        changed = true;
    }
    if !process.stopped {
        if let Some(failure) = analysis.failure.clone() {
            if process.failure.as_deref() != Some(failure.as_str()) {
                process.failure = Some(failure);
                changed = true;
            }
            if matches!(process.phase, Phase::Starting | Phase::Running) {
                process.phase = Phase::Failed;
                changed = true;
            }
        }
        if analysis.started {
            if process.phase != Phase::Running {
                process.phase = Phase::Running;
                changed = true;
            }
            if process.failure.is_some() {
                process.failure = None;
                changed = true;
            }
            if let Some(port) = analysis.port {
                update_port(process, port, &mut changed);
            }
        }
    }
    let mut finished = false;
    if let Some(exit) = exit {
        let code = exit.get("code").and_then(Value::as_i64);
        let signal = exit
            .get("signal")
            .and_then(Value::as_str)
            .map(str::to_owned);
        process.exit = Some(ExitInfo { code, signal });
        process.stop_flag.store(true, Ordering::Relaxed);
        if process.stopped {
            process.phase = Phase::Stopped;
        } else if process.phase != Phase::Failed {
            process.phase = if code == Some(0) {
                Phase::Exited
            } else {
                Phase::Failed
            };
        }
        changed = true;
        finished = true;
    }
    (changed, finished)
}

fn apply_closed(
    shared: &Arc<Mutex<State>>,
    app_id: &str,
    terminal_id: u64,
    generation: u64,
) -> bool {
    let mut state = lock(shared);
    let Some(process) = state.processes.get_mut(app_id) else {
        return false;
    };
    if process.terminal_id != terminal_id || process.generation != generation {
        return false;
    }
    if process.stopped || !process.active() {
        return false;
    }
    process.stop_flag.store(true, Ordering::Relaxed);
    process.phase = Phase::Exited;
    true
}

fn update_port(process: &mut ProcessState, port: u16, changed: &mut bool) {
    if process.port == Some(port) {
        return;
    }
    process.port = Some(port);
    process.app_url = Some(format!("http://localhost:{port}{}", process.context_path));
    *changed = true;
}
