use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::mount::cache::fnv1a64;
use crate::mount::path::{
    entry_relative, extension_of, file_stem, parent_inner, same_family, split_directory,
};
use crate::mount::view::ReadSeek;
use crate::mount::{path, Error, Mount, Target};
use archive::CpkArchive;

impl Mount {
    pub fn read(&self, raw: &str) -> Result<Vec<u8>, Error> {
        match self.target(raw)? {
            Target::Disk(path) => {
                std::fs::read(&path).map_err(|error| Error::Io(error.to_string()))
            }
            Target::Archived {
                cpk,
                inner,
                archive,
            } => {
                if inner.is_empty() {
                    return std::fs::read(&cpk).map_err(|error| Error::Io(error.to_string()));
                }
                let index = archive
                    .find(&inner)
                    .ok_or_else(|| Error::NotFound(raw.to_string()))?;
                Ok((*self.archive_bytes(&cpk, &archive, index)?).clone())
            }
        }
    }

    pub fn read_head(&self, raw: &str, max: usize) -> Result<Vec<u8>, Error> {
        let mut data = self.read(raw)?;
        data.truncate(max.clamp(1, 64 * 1024));
        Ok(data)
    }

    pub fn open(&self, raw: &str) -> Result<Box<dyn ReadSeek + Send>, Error> {
        match self.target(raw)? {
            Target::Disk(path) => {
                let file = File::open(&path).map_err(|error| Error::Io(error.to_string()))?;
                Ok(Box::new(BufReader::new(file)))
            }
            Target::Archived {
                cpk,
                inner,
                archive,
            } => {
                if inner.is_empty() {
                    let file = File::open(&cpk).map_err(|error| Error::Io(error.to_string()))?;
                    return Ok(Box::new(BufReader::new(file)));
                }
                let index = archive
                    .find(&inner)
                    .ok_or_else(|| Error::NotFound(raw.to_string()))?;

                if self.wants_spill(index, &archive) {
                    let path = self.materialize_entry(&cpk, &archive, index)?;
                    let file = File::open(&path).map_err(|error| Error::Io(error.to_string()))?;
                    return Ok(Box::new(BufReader::new(file)));
                }

                let bytes = self.archive_bytes(&cpk, &archive, index)?;
                Ok(Box::new(Cursor::new((*bytes).clone())))
            }
        }
    }

    pub fn peers(&self, raw: &str) -> Vec<String> {
        let (directory, _) = split_directory(raw);
        match path::split(raw) {
            path::Split::Disk(_) => std::fs::read_dir(Path::new(&directory))
                .map(|entries| {
                    entries
                        .flatten()
                        .filter(|entry| {
                            entry
                                .file_type()
                                .map(|kind| kind.is_file())
                                .unwrap_or(false)
                        })
                        .filter_map(|entry| entry.file_name().into_string().ok())
                        .collect()
                })
                .unwrap_or_default(),
            path::Split::Archive { cpk, inner } => {
                let parent = parent_inner(inner);
                let Ok(archive) = self.archive(cpk) else {
                    return Vec::new();
                };
                archive
                    .child_entries(&parent)
                    .into_iter()
                    .map(|index| archive.entries()[index].name.clone())
                    .collect()
            }
        }
    }

    pub fn walk_names(&self, raw: &str, depth: u8) -> Vec<String> {
        match path::split(raw) {
            path::Split::Disk(path) => {
                let root = Path::new(path);
                if !root.is_dir() {
                    return Vec::new();
                }
                walkdir::WalkDir::new(root)
                    .max_depth(depth as usize + 1)
                    .follow_links(false)
                    .into_iter()
                    .flatten()
                    .filter(|entry| entry.file_type().is_file())
                    .filter_map(|entry| entry.file_name().to_str().map(|name| name.to_string()))
                    .collect()
            }
            path::Split::Archive { cpk, inner } => {
                let Ok(archive) = self.archive(cpk) else {
                    return Vec::new();
                };
                let base = inner.trim_matches(['\\', '/']).replace('\\', "/");
                let allowed = depth as usize + 1;
                archive
                    .entries()
                    .iter()
                    .filter(|entry| {
                        if base.is_empty() {
                            return entry.dir.matches('/').count() < allowed;
                        }
                        let nested = format!("{base}/");
                        entry.dir.starts_with(&nested)
                            && entry.dir[base.len() + 1..].matches('/').count() < allowed
                    })
                    .map(|entry| entry.name.clone())
                    .collect()
            }
        }
    }

    pub fn real(&self, raw: &str) -> Result<PathBuf, Error> {
        match self.target(raw)? {
            Target::Disk(path) => Ok(path),
            Target::Archived {
                cpk,
                inner,
                archive,
            } => {
                if inner.is_empty() {
                    return Ok(PathBuf::from(cpk));
                }
                if let Some(index) = archive.find(&inner) {
                    return self.materialize_family(&cpk, &archive, index);
                }
                if archive.has_dir(&inner) {
                    return self.materialize_tree(&cpk, &archive, &inner);
                }
                Err(Error::NotFound(raw.to_string()))
            }
        }
    }

    fn wants_spill(&self, index: usize, archive: &CpkArchive) -> bool {
        self.spill.is_some()
            && archive
                .entry(index)
                .map(|entry| entry.extract_size > self.spill_threshold)
                .unwrap_or(false)
    }

    fn bucket(&self, cpk: &str) -> Option<PathBuf> {
        self.spill
            .as_ref()
            .map(|root| root.join(format!("{:016x}", fnv1a64(&cpk.to_lowercase()))))
    }

    fn materialize_entry(
        &self,
        cpk: &str,
        archive: &CpkArchive,
        index: usize,
    ) -> Result<PathBuf, Error> {
        let Some(bucket) = self.bucket(cpk) else {
            return Err(Error::Io(
                "no archive cache directory is configured".to_string(),
            ));
        };
        let entry = archive
            .entry(index)
            .ok_or_else(|| Error::NotFound(cpk.to_string()))?;
        let target = bucket.join(entry_relative(entry));
        if !target.is_file() {
            write_entry(archive, index, &target)?;
        }
        Ok(target)
    }

    fn materialize_family(
        &self,
        cpk: &str,
        archive: &CpkArchive,
        index: usize,
    ) -> Result<PathBuf, Error> {
        let path = self.materialize_entry(cpk, archive, index)?;
        let Some(entry) = archive.entry(index) else {
            return Ok(path);
        };
        let stem = file_stem(&entry.name);
        let directory = entry.dir.clone();

        for (other_index, other) in archive.entries().iter().enumerate() {
            if other_index == index || other.dir != directory {
                continue;
            }
            if !same_family(&file_stem(&other.name), &stem) {
                continue;
            }
            let _ = self.materialize_entry(cpk, archive, other_index);
        }

        if extension_of(&entry.name) == "rsc" {
            let pool = archive.entries().iter().position(|candidate| {
                candidate
                    .dir
                    .eq_ignore_ascii_case(formats::rsc::resolve::POOL_DIR)
                    && candidate
                        .name
                        .eq_ignore_ascii_case(formats::rsc::resolve::POOL_FILE)
            });
            if let Some(pool) = pool {
                let _ = self.materialize_entry(cpk, archive, pool);
            }
        }

        Ok(path)
    }

    fn materialize_tree(
        &self,
        cpk: &str,
        archive: &CpkArchive,
        inner: &str,
    ) -> Result<PathBuf, Error> {
        let Some(bucket) = self.bucket(cpk) else {
            return Err(Error::Io(
                "no archive cache directory is configured".to_string(),
            ));
        };
        let prefix = inner.trim_matches('/');
        let nested = format!("{prefix}/");
        let mut written = 0usize;

        for (index, entry) in archive.entries().iter().enumerate() {
            let inside = prefix.is_empty() || entry.dir == prefix || entry.dir.starts_with(&nested);
            if !inside {
                continue;
            }
            let target = bucket.join(entry_relative(entry));
            if !target.is_file() {
                write_entry(archive, index, &target)?;
            }
            written += 1;
        }

        if written == 0 {
            return Err(Error::NotFound(inner.to_string()));
        }
        Ok(if prefix.is_empty() {
            bucket
        } else {
            bucket.join(prefix.replace('/', "\\"))
        })
    }

    fn archive_bytes(
        &self,
        cpk: &str,
        archive: &CpkArchive,
        index: usize,
    ) -> Result<Arc<Vec<u8>>, Error> {
        let key = format!("{cpk}|{index}");

        if let Ok(cache) = self.bytes.lock() {
            if let Some(hit) = cache.get(&key) {
                return Ok(hit);
            }
        }

        if self.wants_spill(index, archive) {
            let path = self.materialize_entry(cpk, archive, index)?;
            let data = std::fs::read(&path).map_err(|error| Error::Io(error.to_string()))?;
            return Ok(Arc::new(data));
        }

        let data = Arc::new(archive.read(index)?);
        if let Ok(mut cache) = self.bytes.lock() {
            cache.put(key, data.clone());
        }
        Ok(data)
    }
}

fn write_entry(archive: &CpkArchive, index: usize, target: &Path) -> Result<(), Error> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|error| Error::Io(error.to_string()))?;
    }
    let data = archive.read(index)?;
    let mut temp = target.as_os_str().to_owned();
    temp.push(".part");
    let temp = PathBuf::from(temp);
    std::fs::write(&temp, &data).map_err(|error| Error::Io(error.to_string()))?;
    std::fs::rename(&temp, target).map_err(|error| Error::Io(error.to_string()))?;
    Ok(())
}

impl formats::Source for Mount {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        Mount::read(self, path).ok()
    }

    fn peers(&self, path: &str) -> Vec<String> {
        Mount::peers(self, path)
    }

    fn walk_names(&self, dir: &str, depth: u8) -> Vec<String> {
        Mount::walk_names(self, dir, depth)
    }
}
