//! Plugin state shared by page handlers and background jobs.

use crate::initializr::{Form, InitError, Metadata};
use crate::properties::{FollowedDoc, ProjectMetadata, read_project_metadata};
use crate::runtime::{RuntimeError, Snapshot};
use crate::springboot::{
    App, EffectiveConfig, Settings, discover_apps, effective_config, parse_args_text,
    prepare_run_options,
};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

#[derive(Clone, Debug, Default)]
pub struct RunOptions {
    pub selected_profiles: Vec<String>,
    pub extra_profiles: String,
    pub args: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Running,
    Stopped,
    Exited,
    Failed,
}

impl Phase {
    pub fn active(self) -> bool {
        matches!(self, Self::Starting | Self::Running)
    }
}

#[derive(Clone, Debug)]
pub struct ExitInfo {
    pub code: Option<i64>,
    pub signal: Option<String>,
}

#[derive(Clone)]
pub struct ProcessState {
    pub terminal_id: u64,
    pub generation: u64,
    pub phase: Phase,
    pub port: Option<u16>,
    pub app_url: Option<String>,
    pub context_path: String,
    pub log_tail: String,
    pub exit: Option<ExitInfo>,
    pub failure: Option<String>,
    pub stopped: bool,
    pub stop_flag: Arc<AtomicBool>,
    pub launched_at: Instant,
}

impl ProcessState {
    pub fn active(&self) -> bool {
        self.phase.active()
    }
}

#[derive(Clone, Default)]
pub struct RuntimeView {
    pub tab: usize,
    pub filter: String,
    pub url_override: String,
    pub snapshot: Option<Snapshot>,
    pub fetching: bool,
    pub error: Option<RuntimeError>,
    pub generation: u64,
}

#[derive(Clone, Debug)]
pub struct InitStatus {
    pub text: String,
    pub error: bool,
}

#[derive(Clone)]
pub struct InitializrState {
    pub metadata: Option<Metadata>,
    pub loading_metadata: bool,
    pub metadata_error: Option<InitError>,
    pub meta_generation: u64,
    pub form: Form,
    pub deps: BTreeSet<String>,
    pub category: usize,
    pub generating: bool,
    pub gen_generation: u64,
    pub status: Option<InitStatus>,
    pub last_generated: Option<PathBuf>,
}

impl InitializrState {
    fn new() -> Self {
        Self {
            metadata: None,
            loading_metadata: false,
            metadata_error: None,
            meta_generation: 0,
            form: Form::new(None),
            deps: BTreeSet::new(),
            category: 0,
            generating: false,
            gen_generation: 0,
            status: None,
            last_generated: None,
        }
    }
}

pub struct State {
    pub settings: Settings,
    pub workspace: Option<PathBuf>,
    pub folders: Vec<PathBuf>,
    pub apps: Vec<App>,
    pub selected_app: Option<String>,
    pub run_options: HashMap<String, RunOptions>,
    pub processes: HashMap<String, ProcessState>,
    pub runtime: HashMap<String, RuntimeView>,
    pub initializr: InitializrState,
    pub project_metadata: ProjectMetadata,
    pub open_pages: HashMap<String, BTreeSet<u64>>,
    pub tab_pages: HashMap<u64, String>,
    pub docs: HashMap<u64, FollowedDoc>,
    pub process_generation: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            workspace: None,
            folders: Vec::new(),
            apps: Vec::new(),
            selected_app: None,
            run_options: HashMap::new(),
            processes: HashMap::new(),
            runtime: HashMap::new(),
            initializr: InitializrState::new(),
            project_metadata: ProjectMetadata::default(),
            open_pages: HashMap::new(),
            tab_pages: HashMap::new(),
            docs: HashMap::new(),
            process_generation: 0,
        }
    }
}

impl State {
    pub fn set_settings(&mut self, value: &Value) -> bool {
        let previous = self.settings.initializr_url.clone();
        self.settings = Settings::from_json(value);
        let changed = self.settings.initializr_url != previous;
        if changed {
            self.initializr.metadata = None;
            self.initializr.metadata_error = None;
            self.initializr.loading_metadata = false;
        }
        changed
    }

    pub fn set_workspace(&mut self, workspace: Option<PathBuf>, folders: Vec<PathBuf>) {
        self.workspace = workspace;
        self.folders = folders;
        self.scan();
    }

    pub fn set_folders(&mut self, folders: Vec<PathBuf>) {
        self.folders = folders;
        self.scan();
    }

    /// Rescan workspace roots for applications and project configuration metadata.
    pub fn scan(&mut self) {
        let mut roots: Vec<PathBuf> = Vec::new();
        if let Some(workspace) = &self.workspace {
            roots.push(workspace.clone());
        }
        roots.extend(self.folders.iter().cloned());
        self.apps = discover_apps(&roots);
        let app_dirs: Vec<PathBuf> = self.apps.iter().map(|app| app.path.clone()).collect();
        self.project_metadata = read_project_metadata(&app_dirs, self.workspace.as_deref());
        let selected_valid = self
            .selected_app
            .as_ref()
            .is_some_and(|id| self.apps.iter().any(|app| &app.id == id));
        if !selected_valid {
            self.selected_app = self.apps.first().map(|app| app.id.clone());
        }
        self.initializr
            .form
            .ensure_parent(self.workspace.as_deref());
    }

    pub fn app(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|app| app.id == id)
    }

    pub fn selected_app(&self) -> Option<&App> {
        self.selected_app.as_deref().and_then(|id| self.app(id))
    }

    pub fn run_options(&self, id: &str) -> RunOptions {
        self.run_options.get(id).cloned().unwrap_or_default()
    }

    pub fn run_options_mut(&mut self, id: &str) -> &mut RunOptions {
        self.run_options.entry(id.to_owned()).or_default()
    }

    /// Resolve profiles and arguments for an app, falling back gracefully for previews.
    pub fn effective_options(&self, id: &str) -> (Vec<String>, Vec<String>) {
        let options = self.run_options(id);
        match prepare_run_options(
            &self.settings,
            &options.selected_profiles,
            &options.extra_profiles,
            &options.args,
        ) {
            Ok(result) => result,
            Err(_) => {
                let profiles = crate::springboot::parse_profile_names(
                    options.selected_profiles.iter().cloned(),
                )
                .unwrap_or_default();
                let args = parse_args_text(&options.args).unwrap_or_default();
                (profiles, args)
            }
        }
    }

    /// Effective configuration using the currently selected run options.
    pub fn effective_config(&self, id: &str) -> EffectiveConfig {
        let Some(app) = self.app(id) else {
            return EffectiveConfig::default();
        };
        let (profiles, args) = self.effective_options(id);
        effective_config(&app.config_data, &profiles, &args)
    }

    /// Actuator URL derived from settings, configuration files and a detected port.
    pub fn default_actuator_url(&self, id: &str) -> Option<String> {
        if !self.settings.actuator_url.is_empty() {
            return Some(self.settings.actuator_url.clone());
        }
        let effective = self.effective_config(id);
        if let Some(url) = effective.actuator_url {
            return Some(url);
        }
        let process = self.processes.get(id)?;
        if !process.active() {
            return None;
        }
        let port = process.port?;
        let base = effective.actuator_base_path;
        if base.is_empty() {
            return None;
        }
        Some(format!("http://127.0.0.1:{port}{base}"))
    }

    pub fn app_url_for(&self, id: &str) -> Option<String> {
        if let Some(process) = self.processes.get(id)
            && let Some(url) = &process.app_url
            && process.active()
        {
            return Some(url.clone());
        }
        self.effective_config(id).app_url
    }

    pub fn runtime_view(&self, id: &str) -> RuntimeView {
        self.runtime.get(id).cloned().unwrap_or_default()
    }

    pub fn runtime_mut(&mut self, id: &str) -> &mut RuntimeView {
        self.runtime.entry(id.to_owned()).or_default()
    }

    pub fn page_open(&self, page: &str) -> bool {
        self.open_pages
            .get(page)
            .is_some_and(|tabs| !tabs.is_empty())
    }

    pub fn record_page_opened(&mut self, page: &str, tab: u64) {
        self.open_pages
            .entry(page.to_owned())
            .or_default()
            .insert(tab);
        self.tab_pages.insert(tab, page.to_owned());
    }

    pub fn record_page_closed(&mut self, tab: u64) {
        if let Some(page) = self.tab_pages.remove(&tab)
            && let Some(tabs) = self.open_pages.get_mut(&page)
        {
            tabs.remove(&tab);
        }
    }

    pub fn running_app_ids(&self) -> Vec<String> {
        self.processes
            .iter()
            .filter(|(_, process)| process.active())
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub fn is_active(&self, app_id: &str) -> bool {
        self.processes.get(app_id).is_some_and(ProcessState::active)
    }
}
