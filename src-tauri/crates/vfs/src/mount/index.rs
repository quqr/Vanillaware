use std::path::Path;
use std::sync::atomic::AtomicBool;

use crate::mount::path::{display_path, extension_of};
use crate::mount::{Error, Mount};
use catalog::{format, IndexEntry, Kind};

pub fn build_index(
    mount: &Mount,
    root: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u32),
) -> Result<Vec<IndexEntry>, Error> {
    let mut entries = catalog::build_index(root, cancel, &mut progress)?;

    let archives: Vec<String> = entries
        .iter()
        .filter(|entry| entry.format.kind == Kind::Archive)
        .map(|entry| entry.path.clone())
        .collect();

    for cpk in archives {
        let Ok(archive) = mount.archive(&cpk) else {
            continue;
        };
        for entry in archive.entries() {
            let ext = extension_of(&entry.name);
            let Some(found) = format::lookup(&ext) else {
                continue;
            };
            entries.push(IndexEntry::new(
                display_path(&cpk, &entry.dir, &entry.name),
                entry.name.clone(),
                found,
            ));
        }
        progress(entries.len() as u32);
    }

    Ok(entries)
}

pub fn index_archive(mount: &Mount, cpk: &str) -> Result<Vec<IndexEntry>, Error> {
    let archive = mount.archive(cpk)?;
    let mut entries = Vec::with_capacity(archive.entries().len());

    if let Some(found) = format::lookup("cpk") {
        let name = Path::new(cpk)
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_default();
        entries.push(IndexEntry::new(cpk.to_string(), name, found));
    }

    for entry in archive.entries() {
        let ext = extension_of(&entry.name);
        let Some(found) = format::lookup(&ext) else {
            continue;
        };
        entries.push(IndexEntry::new(
            display_path(cpk, &entry.dir, &entry.name),
            entry.name.clone(),
            found,
        ));
    }

    Ok(entries)
}
