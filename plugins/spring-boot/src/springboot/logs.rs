//! Reading Spring Boot console output: startup markers, port and fatal errors.

use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogAnalysis {
    pub started: bool,
    pub port: Option<u16>,
    pub failure: Option<String>,
}

static ANSI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]").unwrap());
static STARTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"Started \S+ in [\d.]+ seconds").unwrap());
static PORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:Tomcat|Netty|Undertow|Jetty)?\s*started on port(?:\(s\))?:? (\d+)").unwrap()
});
static PORT_IN_USE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"Web server failed to start\. Port \d+ was already in use\.?").unwrap()
});

pub fn strip_ansi(text: &str) -> String {
    ANSI.replace_all(text, "").into_owned()
}

/// Analyse a terminal tail. A started application wins over stale failure text from
/// an earlier attempt because restarts may reuse the same terminal history.
pub fn analyze_output(output: &str) -> LogAnalysis {
    let clean = strip_ansi(output);
    let started = STARTED.is_match(&clean);
    let port = if started {
        PORT.captures_iter(&clean)
            .filter_map(|captures| captures.get(1))
            .filter_map(|matched| matched.as_str().parse::<u16>().ok())
            .filter(|port| *port > 0)
            .last()
    } else {
        None
    };
    let failure = if started {
        None
    } else {
        extract_failure(&clean)
    };
    LogAnalysis {
        started,
        port,
        failure,
    }
}

fn extract_failure(text: &str) -> Option<String> {
    if let Some(found) = PORT_IN_USE.find(text) {
        return Some(found.as_str().to_owned());
    }
    let failed = text.contains("APPLICATION FAILED TO START");
    if !failed {
        return None;
    }
    let lines: Vec<&str> = text.lines().collect();
    if let Some(index) = lines.iter().position(|line| line.contains("Description:")) {
        if let Some(line) = lines
            .iter()
            .skip(index + 1)
            .map(|line| line.trim())
            .find(|line| !line.is_empty())
        {
            return Some(line.chars().take(240).collect());
        }
    }
    Some("APPLICATION FAILED TO START".to_owned())
}

/// Keep at most `max_chars` characters from the end of `text`, dropping a partial
/// first line when the tail was cut in the middle of a line.
pub fn tail(output: &str, max_chars: usize) -> String {
    let clean = strip_ansi(output);
    let count = clean.chars().count();
    if count <= max_chars {
        return clean;
    }
    let skip = count - max_chars;
    let cut = clean
        .char_indices()
        .nth(skip)
        .map(|(index, _)| index)
        .unwrap_or(0);
    let tail = &clean[cut..];
    match tail.find('\n') {
        Some(newline) if newline + 1 < tail.len() => tail[newline + 1..].to_owned(),
        _ => tail.to_owned(),
    }
}
