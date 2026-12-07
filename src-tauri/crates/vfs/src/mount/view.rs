use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::mount::cache::{cpk_mtime_ms, mtime_ms, Cached, Key};
use crate::mount::path::{display_path, display_self, file_stem, parent_of, split_directory};
use crate::mount::{Error, Mount, Stat, Target};
use archive::CpkArchive;
use catalog::dto::{DirEntryDto, DirListingDto, FileEntryDto};
use catalog::{format, Kind};

pub trait ReadSeek: Read + Seek {}

impl<T: Read + Seek> ReadSeek for T {}

impl Mount {
    pub fn target(&self, raw: &str) -> Result<Target, Error> {
        match crate::mount::path::split(raw) {
            crate::mount::path::Split::Disk(path) => Ok(Target::Disk(PathBuf::from(path))),
            crate::mount::path::Split::Archive { cpk, inner } => Ok(Target::Archived {
                cpk: cpk.to_string(),
                inner: inner.replace('\\', "/"),
                archive: self.archive(cpk)?,
            }),
        }
    }

    pub fn archive(&self, cpk: &str) -> Result<Arc<CpkArchive>, Error> {
        let metadata = std::fs::metadata(cpk).map_err(|_| Error::NotFound(cpk.to_string()))?;
        let key = Key {
            path: cpk.to_string(),
            size: metadata.len(),
            mtime_ms: mtime_ms(&metadata),
        };

        if let Ok(cache) = self.archives.lock() {
            if let Some(hit) = cache.iter().find(|cached| cached.key == key) {
                return Ok(hit.archive.clone());
            }
        }

        let archive =
            Arc::new(
                CpkArchive::open(Path::new(cpk)).map_err(|source| Error::ArchiveAt {
                    path: cpk.to_string(),
                    source,
                })?,
            );
        if let Ok(mut cache) = self.archives.lock() {
            cache.retain(|cached| cached.key != key);
            cache.insert(
                0,
                Cached {
                    key,
                    archive: archive.clone(),
                },
            );
            cache.truncate(self.capacity);
        }
        Ok(archive)
    }

    pub fn list(&self, raw: &str) -> Result<DirListingDto, Error> {
        match self.target(raw)? {
            Target::Disk(path) => self.list_disk(&path),
            Target::Archived {
                cpk,
                inner,
                archive,
            } => Ok(self.list_archive(&cpk, &inner, &archive)),
        }
    }

    fn list_disk(&self, path: &Path) -> Result<DirListingDto, Error> {
        let mut listing = catalog::list_dir(path)?;
        let mut promoted: Vec<DirEntryDto> = Vec::new();

        listing.files.retain(|file| {
            if file.kind == Kind::Archive {
                promoted.push(DirEntryDto {
                    path: file.path.clone(),
                    name: file.name.clone(),
                    kind: Some(Kind::Archive),
                });
                return false;
            }
            true
        });

        if !promoted.is_empty() {
            listing.dirs.append(&mut promoted);
            listing.dirs.sort_by_key(|entry| entry.name.to_lowercase());
        }

        Ok(listing)
    }

    fn list_archive(&self, cpk: &str, inner: &str, archive: &CpkArchive) -> DirListingDto {
        let stamp = cpk_mtime_ms(cpk);

        let dirs: Vec<DirEntryDto> = archive
            .child_dirs(inner)
            .into_iter()
            .map(|name| DirEntryDto {
                path: display_path(cpk, inner, &name),
                name,
                kind: None,
            })
            .collect();

        let mut hidden_files = 0u32;
        let mut files: Vec<FileEntryDto> = Vec::new();
        for index in archive.child_entries(inner) {
            let entry = &archive.entries()[index];
            let ext = crate::mount::path::extension_of(&entry.name);
            let Some(found) = format::lookup(&ext) else {
                hidden_files += 1;
                continue;
            };
            files.push(FileEntryDto {
                path: display_path(cpk, inner, &entry.name),
                name: entry.name.clone(),
                ext: found.ext.to_string(),
                size: entry.extract_size,
                mtime_ms: stamp,
                kind: found.kind,
                label: found.label,
                icon: found.kind.icon(),
                viewers: found.viewers,
                has_thumb: found.has_thumb,
            });
        }
        files.sort_by_key(|file| file.name.to_lowercase());

        DirListingDto {
            path: display_self(cpk, inner),
            parent: parent_of(cpk, inner),
            dirs,
            files,
            hidden_files,
            warnings: Vec::new(),
        }
    }

    pub fn stat(&self, raw: &str) -> Result<Stat, Error> {
        match self.target(raw)? {
            Target::Disk(path) => {
                let metadata =
                    std::fs::metadata(&path).map_err(|_| Error::NotFound(raw.to_string()))?;
                Ok(Stat {
                    size: metadata.len(),
                    mtime_ms: mtime_ms(&metadata),
                    is_dir: metadata.is_dir(),
                })
            }
            Target::Archived {
                cpk,
                inner,
                archive,
            } => {
                let stamp = cpk_mtime_ms(&cpk);
                if inner.is_empty() {
                    let size = std::fs::metadata(&cpk).map(|meta| meta.len()).unwrap_or(0);
                    return Ok(Stat {
                        size,
                        mtime_ms: stamp,
                        is_dir: true,
                    });
                }
                if let Some(index) = archive.find(&inner) {
                    return Ok(Stat {
                        size: archive.entries()[index].extract_size,
                        mtime_ms: stamp,
                        is_dir: false,
                    });
                }
                if archive.has_dir(&inner) {
                    return Ok(Stat {
                        size: 0,
                        mtime_ms: stamp,
                        is_dir: true,
                    });
                }
                Err(Error::NotFound(raw.to_string()))
            }
        }
    }

    pub fn file_meta(&self, raw: &str) -> Result<catalog::FileMetaDto, Error> {
        match self.target(raw)? {
            Target::Disk(path) => catalog::file_meta(&path).map_err(Error::Fs),
            Target::Archived { cpk, inner, .. } if inner.is_empty() => {
                let found =
                    format::lookup("cpk").ok_or_else(|| Error::NotFound(raw.to_string()))?;
                let metadata = std::fs::metadata(&cpk).map_err(|_| Error::NotFound(cpk.clone()))?;
                let name = Path::new(&cpk)
                    .file_name()
                    .map(|value| value.to_string_lossy().into_owned())
                    .unwrap_or_else(|| cpk.clone());

                Ok(catalog::FileMetaDto {
                    entry: catalog::dto::FileEntryDto {
                        path: raw.to_string(),
                        name,
                        ext: found.ext.to_string(),
                        size: metadata.len(),
                        mtime_ms: mtime_ms(&metadata),
                        kind: found.kind,
                        label: found.label,
                        icon: found.kind.icon(),
                        viewers: found.viewers,
                        has_thumb: found.has_thumb,
                    },
                    related: Vec::new(),
                })
            }
            Target::Archived { .. } => {
                let (parent, name) = split_directory(raw);
                let listing = self.list(&parent)?;
                let entry = listing
                    .files
                    .iter()
                    .find(|file| file.name.eq_ignore_ascii_case(&name))
                    .ok_or_else(|| Error::NotFound(raw.to_string()))?
                    .clone();

                let stem = file_stem(&name);
                let related = listing
                    .files
                    .iter()
                    .filter(|other| !other.name.eq_ignore_ascii_case(&entry.name))
                    .filter(|other| file_stem(&other.name).eq_ignore_ascii_case(&stem))
                    .map(|other| catalog::RelatedFileDto {
                        path: other.path.clone(),
                        name: other.name.clone(),
                        ext: other.ext.clone(),
                        kind: other.kind,
                        label: other.label,
                    })
                    .collect();

                Ok(catalog::FileMetaDto { entry, related })
            }
        }
    }

    pub fn sibling_container(&self, raw: &str) -> Option<String> {
        let (directory, name) = split_directory(raw);
        let stem = file_stem(&name);
        let lower = name.to_lowercase();
        let extension = lower
            .rsplit_once('.')
            .map(|(_, ext)| ext)
            .unwrap_or_default();
        if extension != "ftx" && extension != "ftp" {
            let peers = self.peers(raw);
            for candidate_extension in ["ftx", "ftp"] {
                let candidate = format!("{stem}.{candidate_extension}");
                if peers
                    .iter()
                    .any(|peer| peer.eq_ignore_ascii_case(&candidate))
                {
                    return Some(format!("{directory}\\{candidate}"));
                }
            }
        }

        let peers = self.peers(raw);
        let matches: Vec<&String> = peers
            .iter()
            .filter(|peer| {
                let Some((other_stem, other_extension)) = peer.rsplit_once('.') else {
                    return false;
                };
                if !other_extension.eq_ignore_ascii_case("ftx")
                    && !other_extension.eq_ignore_ascii_case("ftp")
                {
                    return false;
                }
                crate::mount::path::numeric_suffix(other_stem, &stem)
            })
            .collect();

        if matches.len() == 1 {
            return Some(format!("{directory}\\{}", matches[0]));
        }
        None
    }

    pub fn summary(&self, cpk: &str) -> Result<archive::CpkSummary, Error> {
        let archive = self.archive(cpk)?;
        Ok(archive.summary().clone())
    }

    pub fn export(&self, raw: &str, out_path: &Path) -> Result<u64, Error> {
        let data = self.read(raw)?;
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| Error::Io(error.to_string()))?;
        }
        std::fs::write(out_path, &data).map_err(|error| Error::Io(error.to_string()))?;
        Ok(data.len() as u64)
    }

    pub fn cache_report(&self) -> (usize, usize, Option<PathBuf>) {
        let (used, budget, entries) = self
            .bytes
            .lock()
            .map(|cache| (cache.used, cache.budget, cache.map_len()))
            .unwrap_or((0, 0, 0));
        let _ = entries;
        (used, budget, self.spill.clone())
    }

    pub fn clear(&self) {
        if let Ok(mut cache) = self.bytes.lock() {
            cache.clear();
        }
        if let Ok(mut cache) = self.archives.lock() {
            cache.clear();
        }
        if let Some(spill) = &self.spill {
            let _ = std::fs::remove_dir_all(spill);
        }
    }
}
