//! Locating the Spring Boot main class in Java and Kotlin sources.

use super::model::MainClass;
use regex::Regex;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const MAX_SOURCE_FILES: usize = 600;
const MAX_SOURCE_BYTES: u64 = 128 * 1024;

static PACKAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*package\s+([\w.]+)\s*;?").unwrap());
static DECLARATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:public\s+)?(?:final\s+|open\s+)?(?:class|object)\s+(\w+)").unwrap()
});
static MAIN_METHOD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:public\s+static\s+void\s+main\s*\(|fun\s+main\s*\()").unwrap()
});
static RUN_ENTRY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z_][A-Za-z0-9_]*\s*\.\s*run\s*\(").unwrap());

pub(super) fn find_main_class(app_dir: &Path) -> Option<MainClass> {
    let mut candidates: Vec<(i32, MainClass)> = Vec::new();
    let mut scanned = 0usize;
    for (relative, suffixes) in [
        ("src/main/java", &[".java"][..]),
        ("src/main/kotlin", &[".kt"][..]),
    ] {
        let root = app_dir.join(relative);
        if root.is_dir() {
            scan_sources(&root, suffixes, &mut scanned, &mut candidates);
        }
        if scanned > MAX_SOURCE_FILES {
            break;
        }
    }
    candidates.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.class.cmp(&right.1.class))
            .then_with(|| left.1.file.cmp(&right.1.file))
    });
    candidates.into_iter().next().map(|(_, found)| found)
}

pub(super) fn main_from_start_class(app_dir: &Path, start_class: &str) -> Option<MainClass> {
    let relative = start_class.replace('.', std::path::MAIN_SEPARATOR_STR);
    for base in ["src/main/java", "src/main/kotlin"] {
        for suffix in [".java", ".kt"] {
            let path = app_dir.join(base).join(format!("{relative}{suffix}"));
            if path.is_file() {
                let text = read_source(&path);
                let short = start_class.rsplit('.').next().unwrap_or(start_class);
                let line = text
                    .lines()
                    .position(|line| {
                        line.contains(&format!("class {short}"))
                            || line.contains(&format!("object {short}"))
                    })
                    .map(|index| index + 1);
                return Some(MainClass {
                    class: start_class.to_owned(),
                    file: path,
                    line,
                });
            }
        }
    }
    None
}

fn scan_sources(
    dir: &Path,
    suffixes: &[&str],
    scanned: &mut usize,
    candidates: &mut Vec<(i32, MainClass)>,
) {
    if *scanned > MAX_SOURCE_FILES {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| entry.path())
        .collect();
    children.sort();
    for path in children {
        if path.is_dir() {
            scan_sources(&path, suffixes, scanned, candidates);
            continue;
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if !suffixes.iter().any(|suffix| name.ends_with(suffix)) {
            continue;
        }
        *scanned += 1;
        if *scanned > MAX_SOURCE_FILES {
            return;
        }
        let text = read_source(&path);
        let spring_boot_app = text.contains("@SpringBootApplication");
        let spring_boot_config =
            text.contains("@SpringBootConfiguration") || text.contains("@EnableAutoConfiguration");
        // Recognise the standard Spring Boot entry point, and `main` methods that delegate to a
        // `*.run(...)` bootstrapper so custom launch wrappers work without framework-specific rules.
        let runs = MAIN_METHOD.is_match(&text) && RUN_ENTRY.is_match(&text);
        if !spring_boot_app && !spring_boot_config && !runs {
            continue;
        }
        let Some(class_name) = capture(&DECLARATION, &text) else {
            continue;
        };
        let qualified = match capture(&PACKAGE, &text) {
            Some(package) => format!("{package}.{class_name}"),
            None => class_name,
        };
        let line = text
            .lines()
            .position(|line| {
                line.contains("@SpringBootApplication")
                    || line.contains("@SpringBootConfiguration")
                    || line.contains("@EnableAutoConfiguration")
                    || (MAIN_METHOD.is_match(line) || RUN_ENTRY.is_match(line))
            })
            .map(|index| index + 1);
        let score = i32::from(spring_boot_app) * 4
            + i32::from(spring_boot_config) * 2
            + i32::from(runs) * 2;
        candidates.push((
            score,
            MainClass {
                class: qualified,
                file: path,
                line,
            },
        ));
    }
}

fn capture(pattern: &Regex, text: &str) -> Option<String> {
    pattern
        .captures(text)
        .and_then(|captures| captures.get(1))
        .map(|matched| matched.as_str().to_owned())
}

fn read_source(path: &Path) -> String {
    let Ok(file) = fs::File::open(path) else {
        return String::new();
    };
    let mut bytes = Vec::new();
    if file.take(MAX_SOURCE_BYTES).read_to_end(&mut bytes).is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
