//! Downloading a generated project archive and extracting it safely.

use super::form::InitError;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;
use zip::ZipArchive;

const MAX_DOWNLOAD_BYTES: u64 = 20 * 1024 * 1024;
const MAX_FILES: usize = 1000;
const MAX_UNPACKED_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Generated {
    pub target: PathBuf,
    pub files: usize,
}

/// Download starter.zip into memory with a size bound.
pub fn download_starter(url: &str) -> Result<Vec<u8>, InitError> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(45))
        .user_agent(concat!("winc-spring-boot/", env!("CARGO_PKG_VERSION")))
        .build();
    let response = agent
        .get(url)
        .set("Accept", "application/zip")
        .call()
        .map_err(|error| InitError::Http(error.to_string()))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(MAX_DOWNLOAD_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| InitError::Http(error.to_string()))?;
    if bytes.len() as u64 > MAX_DOWNLOAD_BYTES {
        return Err(InitError::Archive(
            "archive is larger than 20 MiB".to_owned(),
        ));
    }
    if !bytes.starts_with(b"PK") {
        return Err(InitError::Archive(
            "server did not return a zip archive".to_owned(),
        ));
    }
    Ok(bytes)
}

struct Entry {
    index: usize,
    path: String,
    directory: bool,
    unix_mode: u32,
}

/// Extract a starter archive under `parent/artifact` without overwriting anything.
///
/// Entries must stay inside `parent/artifact` and symbolic links are rejected. A
/// leading `artifact/` folder (as start.spring.io produces for `baseDir`) is stripped
/// so the project files land directly in the target folder.
pub fn extract_starter(
    bytes: &[u8],
    parent: &Path,
    artifact: &str,
) -> Result<Generated, InitError> {
    if !bytes.starts_with(b"PK") {
        return Err(InitError::Archive("not a zip archive".to_owned()));
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| InitError::Archive(format!("invalid archive: {error}")))?;
    let mut entries: Vec<Entry> = Vec::new();
    let mut total: u64 = 0;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| InitError::Archive(error.to_string()))?;
        let raw_name = entry.name().replace('\\', "/");
        let safe = normalize_entry(&raw_name)?;
        if safe.is_empty() {
            continue;
        }
        let mode = entry.unix_mode().unwrap_or(0);
        if mode & 0o170000 == 0o120000 {
            return Err(InitError::Archive(format!(
                "symbolic link entry: {raw_name}"
            )));
        }
        total = total
            .checked_add(entry.size())
            .ok_or_else(|| InitError::Archive("archive is too large".to_owned()))?;
        if total > MAX_UNPACKED_BYTES {
            return Err(InitError::Archive(
                "unpacked project exceeds 50 MiB".to_owned(),
            ));
        }
        if entries.len() >= MAX_FILES {
            return Err(InitError::Archive(
                "archive has too many entries".to_owned(),
            ));
        }
        entries.push(Entry {
            index,
            path: safe,
            directory: entry.is_dir(),
            unix_mode: mode,
        });
    }
    if entries.is_empty() {
        return Err(InitError::Archive("archive is empty".to_owned()));
    }
    let prefix = format!("{artifact}/");
    let rooted_at_artifact = entries.iter().all(|entry| {
        entry.path == artifact
            || entry.path.starts_with(&prefix)
            || entry.path == prefix.trim_end_matches('/')
    });
    let target = parent.join(artifact);
    if target.exists() {
        return Err(InitError::TargetExists(
            target.to_string_lossy().into_owned(),
        ));
    }
    let destination_root = target.clone();
    let keep_archive_paths = !rooted_at_artifact;
    fs::create_dir_all(parent).map_err(|error| {
        InitError::Archive(format!("cannot create {}: {error}", parent.display()))
    })?;
    if let Err(error) = write_entries(
        &mut archive,
        &entries,
        &destination_root,
        keep_archive_paths,
        artifact,
    ) {
        let _ = fs::remove_dir_all(&target);
        return Err(error);
    }
    let files = entries.iter().filter(|entry| !entry.directory).count();
    Ok(Generated { target, files })
}

fn normalize_entry(name: &str) -> Result<String, InitError> {
    if name.contains('\0') {
        return Err(InitError::Archive("entry contains NUL".to_owned()));
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return Err(InitError::Archive(format!("absolute entry: {name}")));
    }
    let bytes = name.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(InitError::Archive(format!("drive entry: {name}")));
    }
    let mut parts = Vec::new();
    for part in name.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return Err(InitError::Archive(format!("parent entry: {name}")));
        }
        parts.push(part);
    }
    Ok(parts.join("/"))
}

fn write_entries(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    entries: &[Entry],
    destination_root: &Path,
    keep_archive_paths: bool,
    artifact: &str,
) -> Result<(), InitError> {
    let prefix = format!("{artifact}/");
    for entry in entries {
        let relative = if keep_archive_paths {
            entry.path.as_str()
        } else if entry.path == artifact {
            ""
        } else {
            entry
                .path
                .strip_prefix(&prefix)
                .unwrap_or(entry.path.as_str())
        };
        if relative.is_empty() {
            continue;
        }
        let target = destination_root.join(relative);
        if entry.directory {
            fs::create_dir_all(&target).map_err(archive_io)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(archive_io)?;
        }
        let mut file = fs::File::create(&target).map_err(archive_io)?;
        let mut data = archive
            .by_index(entry.index)
            .map_err(|error| InitError::Archive(error.to_string()))?;
        std::io::copy(&mut data, &mut file).map_err(archive_io)?;
        #[cfg(unix)]
        if entry.unix_mode != 0 {
            use std::os::unix::fs::PermissionsExt;
            let mode = entry.unix_mode & 0o777;
            if mode != 0 {
                fs::set_permissions(&target, fs::Permissions::from_mode(mode))
                    .map_err(archive_io)?;
            }
        }
    }
    Ok(())
}

fn archive_io(error: std::io::Error) -> InitError {
    InitError::Archive(error.to_string())
}
