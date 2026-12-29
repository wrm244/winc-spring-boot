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

#[derive(Clone, Debug)]
pub struct RunOptions {
    pub selected_profiles: Vec<String>,
    pub extra_profiles: String,
    pub args: String,
    pub vm_options: String,
    pub on_update: String,
    pub on_defocus: String,
    pub jre: String,
    pub store_in_project: bool,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            selected_profiles: Vec::new(),
            extra_profiles: String::new(),
            args: String::new(),
            vm_options: String::new(),
            on_update: "menu".to_owned(),
            on_defocus: "none".to_owned(),
            jre: String::new(),
            store_in_project: false,
        }
    }
}

impl RunOptions {
    /// Active profiles shown in the IDEA-style "活动 profiles" field.
    pub fn active_profiles_text(&self) -> String {
        let mut names: Vec<String> = Vec::new();
        for raw in self.selected_profiles.iter().cloned().chain(
            self.extra_profiles
                .split(',')
                .map(str::trim)
                .map(str::to_owned),
        ) {
            let name = raw.trim();
            if !name.is_empty() && !names.iter().any(|existing| existing == name) {
                names.push(name.to_owned());
            }
        }
        names.join(",")
    }

    pub fn set_active_profiles_text(&mut self, text: &str) {
        let names: Vec<String> = text
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect();
        self.selected_profiles = names;
        self.extra_profiles.clear();
    }
}

#[derive(Clone, Debug)]
pub struct RunConfiguration {
    pub id: String,
    pub service_id: String,
    pub name: String,
    pub is_default: bool,
    pub options: RunOptions,
}

impl RunConfiguration {
    pub fn display_name<'a>(&'a self, app_name: &'a str) -> &'a str {
        let trimmed = self.name.trim();
        if trimmed.is_empty() {
            app_name
        } else {
            trimmed
        }
    }
}

pub fn default_config_id(app_id: &str) -> String {
    format!("default:{app_id}")
}

fn options_to_json(options: &RunOptions) -> Value {
    serde_json::json!({
        "selectedProfiles": options.selected_profiles,
        "extraProfiles": options.extra_profiles,
        "args": options.args,
        "vmOptions": options.vm_options,
        "onUpdate": options.on_update,
        "onDefocus": options.on_defocus,
        "jre": options.jre,
        "storeInProject": options.store_in_project,
    })
}

fn options_from_json(value: &Value) -> RunOptions {
    let mut options = RunOptions::default();
    if let Some(profiles) = value.get("selectedProfiles").and_then(Value::as_array) {
        options.selected_profiles = profiles
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
    }
    if let Some(text) = value.get("extraProfiles").and_then(Value::as_str) {
        options.extra_profiles = text.to_owned();
    }
    if let Some(text) = value.get("args").and_then(Value::as_str) {
        options.args = text.to_owned();
    }
    if let Some(text) = value.get("vmOptions").and_then(Value::as_str) {
        options.vm_options = text.to_owned();
    }
    if let Some(text) = value.get("onUpdate").and_then(Value::as_str) {
        options.on_update = text.to_owned();
    }
    if let Some(text) = value.get("onDefocus").and_then(Value::as_str) {
        options.on_defocus = text.to_owned();
    }
    if let Some(text) = value.get("jre").and_then(Value::as_str) {
        options.jre = text.to_owned();
    }
    if let Some(flag) = value.get("storeInProject").and_then(Value::as_bool) {
        options.store_in_project = flag;
    }
    options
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
    pub configs: Vec<RunConfiguration>,
    pub selected_config: Option<String>,
    pub custom_counter: u64,
    pub processes: HashMap<String, ProcessState>,
    pub runtime: HashMap<String, RuntimeView>,
    pub initializr: InitializrState,
    pub project_metadata: ProjectMetadata,
    pub open_pages: HashMap<String, BTreeSet<u64>>,
    pub tab_pages: HashMap<u64, String>,
    pub docs: HashMap<u64, FollowedDoc>,
    pub process_generation: u64,
    /// Uncommitted edits per configuration id for the Run Configuration form.
    pub drafts: HashMap<String, RunConfiguration>,
    /// Configuration shown by each open Run Configuration page tab.
    pub tab_configs: HashMap<u64, String>,
    /// Backing `.springrun` file path string -> configuration id.
    pub file_configs: HashMap<String, String>,
    /// Last click on a tree item (`item id`, timestamp) for double-click to run.
    pub last_tree_click: Option<(String, std::time::Instant)>,
    configs_loaded: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            workspace: None,
            folders: Vec::new(),
            apps: Vec::new(),
            selected_app: None,
            configs: Vec::new(),
            selected_config: None,
            custom_counter: 0,
            processes: HashMap::new(),
            runtime: HashMap::new(),
            initializr: InitializrState::new(),
            project_metadata: ProjectMetadata::default(),
            open_pages: HashMap::new(),
            tab_pages: HashMap::new(),
            docs: HashMap::new(),
            process_generation: 0,
            drafts: HashMap::new(),
            tab_configs: HashMap::new(),
            file_configs: HashMap::new(),
            last_tree_click: None,
            configs_loaded: false,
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
        if self.workspace != workspace {
            self.configs.clear();
            self.selected_config = None;
            self.configs_loaded = false;
        }
        self.workspace = workspace;
        self.folders = folders;
        self.scan();
    }

    pub fn set_folders(&mut self, folders: Vec<PathBuf>) {
        if self.folders != folders {
            self.configs.clear();
            self.configs_loaded = false;
        }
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
        self.sync_configs();
        self.load_saved_configurations();
        self.initializr
            .form
            .ensure_parent(self.workspace.as_deref());
    }

    /// Keep one default run configuration per discovered service and drop stale ones.
    pub fn sync_configs(&mut self) {
        self.configs
            .retain(|config| self.apps.iter().any(|app| app.id == config.service_id));
        for app in &self.apps {
            let id = default_config_id(&app.id);
            if !self.configs.iter().any(|config| config.id == id) {
                self.configs.push(RunConfiguration {
                    id,
                    service_id: app.id.clone(),
                    name: app.name.clone(),
                    is_default: true,
                    options: RunOptions::default(),
                });
            }
        }
        if self.apps.is_empty() {
            self.selected_app = None;
            self.selected_config = None;
            return;
        }
        if !self
            .selected_app
            .as_ref()
            .is_some_and(|id| self.apps.iter().any(|app| &app.id == id))
        {
            self.selected_app = self.apps.first().map(|app| app.id.clone());
        }
        let selected_valid = self.selected_config.as_deref().is_some_and(|id| {
            self.configs
                .iter()
                .find(|config| config.id == id)
                .is_some_and(|config| {
                    self.selected_app.as_deref() == Some(config.service_id.as_str())
                })
        });
        if !selected_valid {
            self.selected_config = self.selected_app.as_deref().map(default_config_id);
        }
        if self
            .selected_config
            .as_deref()
            .is_some_and(|id| !self.configs.iter().any(|config| config.id == id))
        {
            self.selected_config = None;
        }
    }

    /// All configurations in stable service order: default first, then custom ones.
    pub fn ordered_configs(&self) -> Vec<&RunConfiguration> {
        let mut ordered = Vec::new();
        for app in &self.apps {
            for config in self
                .configs
                .iter()
                .filter(|config| config.service_id == app.id && config.is_default)
            {
                ordered.push(config);
            }
            for config in self
                .configs
                .iter()
                .filter(|config| config.service_id == app.id && !config.is_default)
            {
                ordered.push(config);
            }
        }
        ordered
    }

    pub fn config(&self, id: &str) -> Option<&RunConfiguration> {
        self.configs.iter().find(|config| config.id == id)
    }

    pub fn config_mut(&mut self, id: &str) -> Option<&mut RunConfiguration> {
        self.configs.iter_mut().find(|config| config.id == id)
    }

    pub fn selected_configuration(&self) -> Option<&RunConfiguration> {
        if let Some(config) = self
            .selected_config
            .as_deref()
            .and_then(|id| self.config(id))
        {
            return Some(config);
        }
        self.selected_app
            .as_deref()
            .and_then(|app_id| self.config(&default_config_id(app_id)))
    }

    /// Select a configuration and synchronize `selected_app`.
    pub fn select_config(&mut self, id: &str) -> bool {
        let Some(service_id) = self
            .configs
            .iter()
            .find(|config| config.id == id)
            .map(|config| config.service_id.clone())
        else {
            return false;
        };
        self.selected_config = Some(id.to_owned());
        self.selected_app = Some(service_id);
        true
    }

    /// Select an application and prefer its default configuration when switching apps.
    pub fn select_app(&mut self, app_id: &str) {
        if !self.apps.iter().any(|app| app.id == app_id) {
            return;
        }
        let current_matches = self
            .selected_config
            .as_deref()
            .and_then(|id| self.config(id))
            .is_some_and(|config| config.service_id == app_id);
        self.selected_app = Some(app_id.to_owned());
        if !current_matches {
            let default = default_config_id(app_id);
            self.selected_config = if self.config(&default).is_some() {
                Some(default)
            } else {
                self.configs
                    .iter()
                    .find(|config| config.service_id == app_id)
                    .map(|config| config.id.clone())
            };
        }
    }

    pub fn active_config_id(&self, app_id: &str) -> Option<String> {
        if let Some(id) = self.selected_config.as_deref()
            && self
                .config(id)
                .is_some_and(|config| config.service_id == app_id)
        {
            return Some(id.to_owned());
        }
        let default = default_config_id(app_id);
        if self.config(&default).is_some() {
            return Some(default);
        }
        self.configs
            .iter()
            .find(|config| config.service_id == app_id)
            .map(|config| config.id.clone())
    }

    pub fn add_custom_config(&mut self, service_id: &str, name: &str) -> Option<String> {
        if !self.apps.iter().any(|app| app.id == service_id) {
            return None;
        }
        self.custom_counter += 1;
        let mut id = format!("custom:{}", self.custom_counter);
        while self.config(&id).is_some() {
            self.custom_counter += 1;
            id = format!("custom:{}", self.custom_counter);
        }
        self.configs.push(RunConfiguration {
            id: id.clone(),
            service_id: service_id.to_owned(),
            name: name.to_owned(),
            is_default: false,
            options: RunOptions::default(),
        });
        self.selected_config = Some(id.clone());
        self.selected_app = Some(service_id.to_owned());
        self.persist_configurations();
        Some(id)
    }

    pub fn remove_config(&mut self, id: &str) -> bool {
        let Some(index) = self
            .configs
            .iter()
            .position(|config| config.id == id && !config.is_default)
        else {
            return false;
        };
        let removed = self.configs.remove(index);
        if self.selected_config.as_deref() == Some(id) {
            self.selected_app = Some(removed.service_id.clone());
            self.selected_config = Some(default_config_id(&removed.service_id));
        }
        self.persist_configurations();
        true
    }

    pub fn reset_config(&mut self, id: &str) -> bool {
        let is_default = self.config(id).is_some_and(|config| config.is_default);
        let app_name = self
            .config(id)
            .and_then(|config| self.apps.iter().find(|app| app.id == config.service_id))
            .map(|app| app.name.clone());
        let Some(config) = self.config_mut(id) else {
            return false;
        };
        config.options = RunOptions::default();
        if is_default && let Some(name) = app_name {
            config.name = name;
        }
        self.persist_configurations();
        true
    }

    pub fn app(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|app| app.id == id)
    }

    pub fn selected_app(&self) -> Option<&App> {
        self.selected_app.as_deref().and_then(|id| self.app(id))
    }

    /// Run options of the active configuration for `app_id`.
    pub fn run_options(&self, app_id: &str) -> RunOptions {
        self.active_config_id(app_id)
            .and_then(|id| self.config(&id))
            .map(|config| config.options.clone())
            .unwrap_or_default()
    }

    pub fn run_options_mut(&mut self, app_id: &str) -> &mut RunOptions {
        let id = self
            .active_config_id(app_id)
            .unwrap_or_else(|| default_config_id(app_id));
        if let Some(index) = self.configs.iter().position(|config| config.id == id) {
            return &mut self.configs[index].options;
        }
        let name = self
            .apps
            .iter()
            .find(|app| app.id == app_id)
            .map(|app| app.name.clone())
            .unwrap_or_else(|| app_id.to_owned());
        self.configs.push(RunConfiguration {
            id,
            service_id: app_id.to_owned(),
            name,
            is_default: true,
            options: RunOptions::default(),
        });
        let index = self.configs.len() - 1;
        &mut self.configs[index].options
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
        self.tab_configs.remove(&tab);
    }

    pub fn config_for_tab(&self, tab: Option<u64>) -> Option<String> {
        tab.and_then(|id| self.tab_configs.get(&id).cloned())
            .or_else(|| self.selected_config.clone())
    }

    /// Returns the draft for `config_id`, cloning from the saved configuration on first open.
    pub fn open_draft(&mut self, config_id: &str) -> Option<RunConfiguration> {
        if let Some(draft) = self.drafts.get(config_id) {
            return Some(draft.clone());
        }
        let saved = self.config(config_id)?.clone();
        self.drafts.insert(config_id.to_owned(), saved.clone());
        Some(saved)
    }

    pub fn commit_draft(&mut self, config_id: &str) -> bool {
        let Some(draft) = self.drafts.remove(config_id) else {
            return self.config(config_id).is_some();
        };
        let change_service = !draft.is_default && self.app(&draft.service_id).is_some();
        if let Some(saved) = self.config_mut(config_id) {
            if change_service {
                saved.service_id = draft.service_id.clone();
            }
            saved.name = draft.name;
            saved.options = draft.options;
        }
        self.select_config(config_id);
        self.persist_configurations();
        true
    }

    pub fn discard_draft(&mut self, config_id: &str) {
        self.drafts.remove(config_id);
    }

    pub fn draft_mut(&mut self, config_id: &str) -> Option<&mut RunConfiguration> {
        self.drafts.get_mut(config_id)
    }

    fn configurations_file(&self) -> PathBuf {
        match &self.workspace {
            Some(root) => root
                .join(".winc")
                .join("spring-boot")
                .join("run-configurations.json"),
            None => std::env::temp_dir()
                .join("winc-spring-boot")
                .join("run-configurations.json"),
        }
    }

    fn load_saved_configurations(&mut self) {
        if self.configs_loaded {
            return;
        }
        self.configs_loaded = true;
        let Ok(text) = std::fs::read_to_string(self.configurations_file()) else {
            return;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            return;
        };
        if let Some(counter) = value.get("customCounter").and_then(Value::as_u64) {
            self.custom_counter = self.custom_counter.max(counter);
        }
        let Some(items) = value.get("configs").and_then(Value::as_array) else {
            return;
        };
        for item in items {
            let (Some(id), Some(service_id)) = (
                item.get("id").and_then(Value::as_str),
                item.get("serviceId").and_then(Value::as_str),
            ) else {
                continue;
            };
            if !self.apps.iter().any(|app| app.id == service_id) {
                continue;
            }
            let name = item
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let options = item
                .get("options")
                .map(options_from_json)
                .unwrap_or_default();
            if let Some(existing) = self.config_mut(id) {
                existing.name = name;
                existing.options = options;
            } else {
                let is_default = item
                    .get("isDefault")
                    .and_then(Value::as_bool)
                    .unwrap_or_else(|| id.starts_with("default:"));
                if is_default {
                    continue;
                }
                self.configs.push(RunConfiguration {
                    id: id.to_owned(),
                    service_id: service_id.to_owned(),
                    name,
                    is_default: false,
                    options,
                });
                if let Some(suffix) = id
                    .strip_prefix("custom:")
                    .and_then(|number| number.parse::<u64>().ok())
                {
                    self.custom_counter = self.custom_counter.max(suffix);
                }
            }
        }
        if self.selected_config.is_none() && !self.configs.is_empty() {
            self.selected_config = Some(self.configs[0].id.clone());
        }
    }

    pub fn persist_configurations(&self) {
        let path = self.configurations_file();
        if let Some(parent) = path.parent()
            && std::fs::create_dir_all(parent).is_err()
        {
            return;
        }
        let configs: Vec<Value> = self
            .configs
            .iter()
            .map(|config| {
                serde_json::json!({
                    "id": config.id,
                    "serviceId": config.service_id,
                    "name": config.name,
                    "isDefault": config.is_default,
                    "options": options_to_json(&config.options),
                })
            })
            .collect();
        let payload = serde_json::json!({
            "version": 1,
            "customCounter": self.custom_counter,
            "configs": configs,
        });
        if let Ok(text) = serde_json::to_string_pretty(&payload) {
            let _ = std::fs::write(path, text);
        }
    }

    /// Ensures a real `.springrun` descriptor file exists for `config_id` and returns its path.
    /// Winc's `winc/openFile` opens `filePages` in the editor area for existing files.
    pub fn config_file_path(&mut self, config_id: &str) -> PathBuf {
        let workspace_key = self
            .workspace
            .as_ref()
            .map(|path| path.to_string_lossy().to_string())
            .unwrap_or_default();
        let digest = format!(
            "{:016x}",
            workspace_key
                .bytes()
                .fold(0xcbf29ce484222325u64, |acc, byte| {
                    (acc ^ u64::from(byte)).wrapping_mul(0x100000001b3)
                })
        );
        let safe_name: String = config_id
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                    ch
                } else {
                    '_'
                }
            })
            .take(80)
            .collect();
        let dir = std::env::temp_dir()
            .join("winc-spring-boot")
            .join("runconfigs")
            .join(&digest);
        let path = dir.join(format!("{safe_name}.springrun"));
        let path_text = path.to_string_lossy().to_string();
        self.file_configs.insert(path_text, config_id.to_owned());
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let payload = serde_json::json!({ "configId": config_id }).to_string();
        let _ = std::fs::write(&path, payload);
        path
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
