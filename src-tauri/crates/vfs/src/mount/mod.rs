mod cache;
mod errors;
mod index;
mod io;
mod path;
mod view;

use std::path::PathBuf;
use std::sync::Mutex;

pub use errors::Error;
pub use index::{build_index, index_archive};
pub use path::{is_archive_path, split, Split, Target};

pub const ARCHIVE_SPILL_DEFAULT: u64 = 32 * 1024 * 1024;

const BYTE_BUDGET_DEFAULT: usize = 64 * 1024 * 1024;
const ARCHIVE_CAPACITY_DEFAULT: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stat {
    pub size: u64,
    pub mtime_ms: u64,
    pub is_dir: bool,
}

pub struct Mount {
    archives: Mutex<Vec<cache::Cached>>,
    bytes: Mutex<cache::ByteCache>,
    spill: Option<PathBuf>,
    spill_threshold: u64,
    capacity: usize,
}

impl Mount {
    pub fn new(spill: Option<PathBuf>) -> Self {
        Self {
            archives: Mutex::new(Vec::new()),
            bytes: Mutex::new(cache::ByteCache::new(BYTE_BUDGET_DEFAULT)),
            spill,
            spill_threshold: ARCHIVE_SPILL_DEFAULT,
            capacity: ARCHIVE_CAPACITY_DEFAULT,
        }
    }
}
