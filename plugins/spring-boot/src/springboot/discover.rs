//! Walking workspace folders to find Spring Boot applications.

use super::config::{effective_config, read_config};
use super::gradle::{parse_gradle, settings_project_name};
use super::model::{App, BuildSystem};
use super::pom::{boot_version, parse_pom};
use super::sources::{find_main_class, main_from_start_class};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_APPS: usize = 64;
const MAX_WALK_DIRS: usize = 6000;
const MAX_DEPTH: usize = 5;
const MAX_TEXT_FILE: u64 = 512 * 1024;

const SKIP_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".idea",
    ".vscode",
    ".gradle",
    ".mvn",
    ".winc",
    "node_modules",
    "target",
    "build",
    "out",
    "dist",
    "bin",
    "src",
    "vendor",
    "venv",
    ".venv",
    "__pycache__",
    "coverage",
    "Pods",
];

fn read_text(path: &Path, limit: u64) -> String {
    let Ok(file) = fs::File::open(path) else {
        return String::new();
    };
    let mut bytes = Vec::new();
    if file.take(limit).read_to_end(&mut bytes).is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn wrapper_names(build: BuildSystem) -> &'static [&'static str] {
    match (build, cfg!(windows)) {
        (BuildSystem::Maven, false) => &["mvnw", "mvnw.cmd"],
        (BuildSystem::Maven, true) => &["mvnw.cmd", "mvnw"],
        (BuildSystem::Gradle, false) => &["gradlew", "gradlew.bat"],
        (BuildSystem::Gradle, true) => &["gradlew.bat", "gradlew"],
    }
}

fn find_wrapper(app_dir: &Path, names: &[&str]) -> (Option<PathBuf>, Option<PathBuf>) {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let mut current = Some(app_dir.to_path_buf());
    for _ in 0..8 {
        let Some(dir) = current else {
            break;
        };
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return (Some(dir), Some(candidate));
            }
        }
        if home.as_deref() == Some(dir.as_path()) {
            break;
        }
        current = dir.parent().map(Path::to_path_buf);
    }
    (None, None)
}

fn relative_id(root: &Path, app_dir: &Path) -> String {
    match app_dir.strip_prefix(root) {
        Ok(relative) if relative.as_os_str().is_empty() => ".".to_owned(),
        Ok(relative) => relative.to_string_lossy().replace('\\', "/"),
        Err(_) => app_dir.to_string_lossy().replace('\\', "/"),
    }
}

fn has_source_dirs(directory: &Path) -> bool {
    directory.join("src/main/java").is_dir() || directory.join("src/main/kotlin").is_dir()
}

fn build_app(
    directory: &Path,
    build: BuildSystem,
    pom: Option<&super::pom::PomInfo>,
    inherited: &BTreeMap<String, String>,
    gradle: Option<&super::gradle::GradleInfo>,
    gradle_name: &str,
) -> Option<App> {
    let (name, packaging, version, dependencies, main_class) = match build {
        BuildSystem::Maven => {
            let info = pom?;
            if info.packaging == "pom" {
                return None;
            }
            let mut main = find_main_class(directory);
            let start = info.start_class.trim();
            if !start.is_empty() && main.as_ref().is_none_or(|found| found.class != start) {
                main = main_from_start_class(directory, start).or(main);
            }
            // A runnable Spring Boot module needs a main class; library modules and
            // aggregator POMs with the plugin in pluginManagement are not services.
            let main = main?;
            let dependencies = info
                .dependencies
                .iter()
                .filter(|(_, artifact)| !artifact.is_empty())
                .map(|(group, artifact)| format!("{group}:{artifact}"))
                .take(64)
                .collect::<Vec<_>>();
            (
                info.display_name(directory, inherited),
                info.packaging.clone(),
                boot_version(info, inherited),
                dependencies,
                Some(main),
            )
        }
        BuildSystem::Gradle => {
            let info = gradle?;
            if !info.plugin && !info.dependency && !has_source_dirs(directory) {
                return None;
            }
            let main = find_main_class(directory)?;
            let name = if gradle_name.is_empty() {
                directory
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("app")
                    .to_owned()
            } else {
                gradle_name.to_owned()
            };
            (
                name,
                "jar".to_owned(),
                info.version.clone(),
                Vec::new(),
                Some(main),
            )
        }
    };
    let (wrapper_dir, wrapper) = find_wrapper(directory, wrapper_names(build));
    let config_data = read_config(directory);
    let profiles = config_data.profile_names.clone();
    let config_files = config_data.files.clone();
    let config = effective_config(&config_data, &[], &[]);
    Some(App {
        id: String::new(),
        name,
        path: directory.to_path_buf(),
        build,
        packaging,
        boot_version: version,
        main_class,
        wrapper_dir,
        wrapper,
        config_data,
        profiles,
        config_files,
        dependencies,
        config,
    })
}

/// Properties inherited from ancestor POMs (for example `revision` and `spring.boot.version`).
fn inherited_properties(directory: &Path, root: &Path) -> BTreeMap<String, String> {
    let mut properties = BTreeMap::new();
    let mut current = directory.parent().map(Path::to_path_buf);
    for _ in 0..6 {
        let Some(dir) = current else {
            break;
        };
        let path = dir.join("pom.xml");
        if path.is_file()
            && let Some(info) = parse_pom(&read_text(&path, MAX_TEXT_FILE))
        {
            for (key, value) in info.properties {
                properties.entry(key).or_insert(value);
            }
        }
        if dir == root {
            break;
        }
        current = dir.parent().map(Path::to_path_buf);
    }
    properties
}

pub fn discover_apps(roots: &[PathBuf]) -> Vec<App> {
    let mut apps: Vec<App> = Vec::new();
    let mut seen_roots: BTreeSet<PathBuf> = BTreeSet::new();
    let mut used_ids: BTreeSet<String> = BTreeSet::new();
    let mut visited = 0usize;
    for (root_index, root) in roots.iter().enumerate() {
        let root = if root.is_absolute() {
            root.clone()
        } else {
            std::env::current_dir().unwrap_or_default().join(root)
        };
        let Ok(canonical) = fs::canonicalize(&root) else {
            continue;
        };
        if !seen_roots.insert(canonical) {
            continue;
        }
        let mut stack = vec![(root.clone(), 0usize)];
        while let Some((dir, depth)) = stack.pop() {
            if apps.len() >= MAX_APPS {
                break;
            }
            visited += 1;
            if visited > MAX_WALK_DIRS {
                break;
            }
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            let mut files: Vec<String> = Vec::new();
            let mut directories: Vec<PathBuf> = Vec::new();
            for entry in entries.filter_map(Result::ok) {
                let name = entry.file_name().to_string_lossy().into_owned();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    if depth + 1 < MAX_DEPTH
                        && !name.starts_with('.')
                        && !SKIP_DIRS.contains(&name.as_str())
                    {
                        directories.push(entry.path());
                    }
                } else {
                    files.push(name);
                }
            }
            let has = |name: &str| files.iter().any(|file| file == name);
            let has_pom = has("pom.xml");
            let has_gradle = has("build.gradle") || has("build.gradle.kts");
            if has_pom || has_gradle {
                let pom = has_pom
                    .then(|| parse_pom(&read_text(&dir.join("pom.xml"), MAX_TEXT_FILE)))
                    .flatten();
                let gradle = has_gradle.then(|| {
                    let build_file = if has("build.gradle") {
                        "build.gradle"
                    } else {
                        "build.gradle.kts"
                    };
                    parse_gradle(&read_text(&dir.join(build_file), MAX_TEXT_FILE))
                });
                let gradle_name = if has_gradle {
                    let settings = if has("settings.gradle") {
                        "settings.gradle"
                    } else {
                        "settings.gradle.kts"
                    };
                    if has(settings) {
                        settings_project_name(&read_text(&dir.join(settings), MAX_TEXT_FILE))
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };
                let mut found = None;
                if let Some(info) = pom.as_ref() {
                    let inherited = inherited_properties(&dir, &root);
                    found = build_app(&dir, BuildSystem::Maven, Some(info), &inherited, None, "");
                }
                if found.is_none()
                    && let Some(info) = gradle.as_ref()
                {
                    let inherited = BTreeMap::new();
                    found = build_app(
                        &dir,
                        BuildSystem::Gradle,
                        None,
                        &inherited,
                        Some(info),
                        &gradle_name,
                    );
                }
                if let Some(mut app) = found
                    && !apps.iter().any(|existing| existing.path == app.path)
                    && apps.len() < MAX_APPS
                {
                    let base = relative_id(&root, &dir);
                    let mut id = base.clone();
                    if used_ids.contains(&id) {
                        id = if base == "." {
                            format!("root{}", root_index + 1)
                        } else {
                            format!("{}/{base}", root_index + 1)
                        };
                    }
                    used_ids.insert(id.clone());
                    app.id = id;
                    apps.push(app);
                }
            }
            directories.sort();
            for directory in directories.into_iter().rev() {
                stack.push((directory, depth + 1));
            }
        }
        if apps.len() >= MAX_APPS {
            break;
        }
    }
    apps.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.path.cmp(&right.path))
    });
    apps
}
