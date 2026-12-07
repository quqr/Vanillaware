use std::path::{Path, PathBuf};

use catalog::{format, Kind};

#[derive(Debug, Clone)]
pub enum Split<'a> {
    Disk(&'a str),
    Archive { cpk: &'a str, inner: &'a str },
}

pub enum Target {
    Disk(PathBuf),
    Archived {
        cpk: String,
        inner: String,
        archive: std::sync::Arc<archive::CpkArchive>,
    },
}

pub fn split(raw: &str) -> Split<'_> {
    let text = raw.trim_end_matches(['\\', '/']);
    let bytes = text.as_bytes();
    let mut component_start = 0usize;

    for index in 0..=bytes.len() {
        let at_end = index == bytes.len();
        if !at_end && bytes[index] != b'\\' && bytes[index] != b'/' {
            continue;
        }

        let component = &text[component_start..index];
        let prefix = &text[..index];
        if is_archive_name(component) && Path::new(prefix).is_file() {
            let inner = if at_end {
                ""
            } else {
                text[index..].trim_start_matches(['\\', '/'])
            };
            return Split::Archive { cpk: prefix, inner };
        }

        if at_end {
            break;
        }
        component_start = index + 1;
    }

    Split::Disk(text)
}

fn is_archive_name(component: &str) -> bool {
    let Some((_, ext)) = component.rsplit_once('.') else {
        return false;
    };
    format::lookup(ext)
        .map(|found| found.kind == Kind::Archive)
        .unwrap_or(false)
}

pub fn is_archive_path(path: &str) -> bool {
    matches!(split(path), Split::Archive { .. })
}

pub(crate) fn extension_of(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

pub(crate) fn display_path(cpk: &str, inner: &str, name: &str) -> String {
    let inner = inner.trim_matches(['\\', '/']);
    if inner.is_empty() {
        format!("{cpk}\\{name}")
    } else {
        format!("{cpk}\\{}\\{name}", inner.replace('/', "\\"))
    }
}

pub(crate) fn display_self(cpk: &str, inner: &str) -> String {
    let inner = inner.trim_matches(['\\', '/']);
    if inner.is_empty() {
        cpk.to_string()
    } else {
        format!("{cpk}\\{}", inner.replace('/', "\\"))
    }
}

pub(crate) fn parent_of(cpk: &str, inner: &str) -> Option<String> {
    let inner = inner.trim_matches(['\\', '/']);
    if inner.is_empty() {
        return Path::new(cpk).parent().map(catalog::fslist::normalize);
    }
    match inner.rfind('/') {
        Some(at) => Some(display_self(cpk, &inner[..at])),
        None => Some(cpk.to_string()),
    }
}

pub(crate) fn parent_inner(inner: &str) -> String {
    let inner = inner.trim_matches(['\\', '/']).replace('\\', "/");
    match inner.rfind('/') {
        Some(at) => inner[..at].to_string(),
        None => String::new(),
    }
}

pub(crate) fn split_directory(raw: &str) -> (String, String) {
    let text = raw.trim_end_matches(['\\', '/']);
    match text.rfind(['\\', '/']) {
        Some(at) => (text[..at].to_string(), text[at + 1..].to_string()),
        None => (String::new(), text.to_string()),
    }
}

pub(crate) fn entry_relative(entry: &archive::CpkEntry) -> PathBuf {
    let mut path = PathBuf::new();
    if !entry.dir.is_empty() {
        path.push(entry.dir.replace('/', "\\"));
    }
    path.push(&entry.name);
    path
}

pub(crate) fn file_stem(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(stem, _)| stem.to_string())
        .unwrap_or_else(|| name.to_string())
}

pub(crate) fn numeric_suffix(candidate: &str, stem: &str) -> bool {
    let candidate = candidate.to_lowercase();
    let stem = stem.to_lowercase();
    candidate.len() > stem.len()
        && candidate.starts_with(&stem)
        && candidate[stem.len()..]
            .chars()
            .all(|character| character.is_ascii_digit())
}

pub(crate) fn same_family(candidate: &str, stem: &str) -> bool {
    candidate.eq_ignore_ascii_case(stem) || numeric_suffix(candidate, stem)
}
