//! Corpus-wide closure gate: every extension the catalog registers must name the
//! self-check that certifies its file is fully consumed, and that check must pass
//! on every sampled file.
//!
//! A format is closed when its declared ranges line up with the file length and
//! every count it reads is consistent - that is exactly what `Builder::check`
//! records. `warnings` mean bytes were skipped; `truncated` only means the viewer
//! hit its node ceiling (100k nodes or a display cap), never that the parse
//! stopped early.
//!
//! ```text
//! $env:VW_CORPUS="F:/Codes/UNICORN OVERLORD/extract/000;F:/Codes/13/13rim ex/extract_data"
//! cargo test -p formats --test format_closure -- --ignored --nocapture
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use formats::document;

const DEFAULT_ROOTS: &[&str] = &[
    r"F:\Codes\UNICORN OVERLORD\extract\000",
    r"F:\Codes\13\13rim ex\extract_data",
    r"F:\Codes\13\13rim dlc ex",
    r"F:\Codes\13\13rim dlc2 ex",
    r"F:\Codes\GrimGrimoire OnceMore\ex",
];
const MAX_PER_EXT: usize = 24;
const MAX_BYTES: u64 = 200 * 1024 * 1024;
const MAX_DEPTH: usize = 12;

/// The one check per extension that proves the file is consumed to the end.
/// `None` means the format has no structural end to prove (plain text, the
/// opaque `bin` fallback that has neither magic nor header) or is owned by
/// another crate's corpus test (CPK).
const CLOSURE: &[(&str, Option<&str>)] = &[
    ("acb", Some("utf.table_size")),
    ("acf", Some("utf.table_size")),
    ("asb", Some("asb.eof")),
    ("awb", Some("awb.total")),
    ("bbs", Some("bbs.closed")),
    ("bin", None),
    ("bst", Some("bst.closed")),
    ("cpk", None),
    ("ctb", Some("ctb.closed")),
    ("drg", Some("drg.commands")),
    ("fmd", Some("fmd.closed")),
    ("fms", Some("fms.trailer")),
    ("fsb", Some("fsb.closed")),
    ("ftp", Some("ftx.payload")),
    ("ftx", Some("ftx.payload")),
    ("gsb", Some("gsb.closed")),
    ("inc", None),
    ("mbp", Some("mbs.body")),
    ("mbs", Some("mbs.body")),
    ("mpd", Some("mpd.size")),
    ("nnd", Some("nnd.payload")),
    ("oeb", Some("bundle.closed")),
    ("orb", Some("bundle.closed")),
    ("osb", Some("osb.closed")),
    ("otm", Some("otm.size")),
    ("rsc", Some("rsc.offsets")),
    ("scb", Some("scb.eof")),
    ("ucb", Some("ucb.size")),
    ("ufb", Some("ufb.eof")),
    ("usm", Some("usm.chain")),
    ("vs2", Some("vs2.size")),
];

struct Row {
    files: usize,
    clean: usize,
    warned: usize,
    truncated: usize,
    missing: usize,
    failed: usize,
    first_problem: Option<String>,
}

impl Row {
    fn new() -> Self {
        Self {
            files: 0,
            clean: 0,
            warned: 0,
            truncated: 0,
            missing: 0,
            failed: 0,
            first_problem: None,
        }
    }

    fn note(&mut self, text: String) {
        if self.first_problem.is_none() {
            self.first_problem = Some(text);
        }
    }
}

#[test]
#[ignore]
fn every_registered_format_proves_its_end() {
    let roots: Vec<PathBuf> = match std::env::var("VW_CORPUS") {
        Ok(value) => value
            .split(';')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(PathBuf::from)
            .collect(),
        Err(_) => DEFAULT_ROOTS.iter().map(PathBuf::from).collect(),
    };

    let registered: BTreeSet<&str> = catalog::format::FORMATS.iter().map(|f| f.ext).collect();
    let closure: BTreeMap<&str, Option<&str>> = CLOSURE.iter().copied().collect();
    assert_eq!(
        registered.len(),
        closure.len(),
        "the closure table must cover every registered extension"
    );

    let mut groups: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for root in &roots {
        collect(root, 0, &mut groups);
    }

    println!(
        "{:<5} {:>5} {:>6} {:>5} {:>6} {:>5}  {:<16} {}",
        "ext", "files", "clean", "warn", "trunc", "fail", "closed by", "first problem"
    );

    let mut absent = Vec::new();
    let mut broken = 0usize;
    for ext in &registered {
        let Some(files) = groups.get(*ext) else {
            absent.push(*ext);
            continue;
        };
        let cap = std::env::var("VW_SAMPLE")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(MAX_PER_EXT);
        let cap = if cap == 0 { files.len().max(1) } else { cap };
        let step = (files.len() / cap).max(1);
        let sample: Vec<&PathBuf> = files.iter().step_by(step).take(cap).collect();
        let expected = closure.get(ext).copied().flatten();
        let mut row = Row::new();

        for path in sample {
            let Ok(metadata) = std::fs::metadata(path) else {
                continue;
            };
            if metadata.len() > MAX_BYTES {
                continue;
            }
            let Ok(bytes) = std::fs::read(path) else {
                continue;
            };
            row.files += 1;
            let arena = match document::parse_bytes(&bytes, ext, None) {
                Ok(arena) => arena,
                Err(error) => {
                    row.failed += 1;
                    row.note(format!("{}: {error}", short(path)));
                    continue;
                }
            };
            let dto = arena.doc(
                0,
                String::new(),
                ext.to_string(),
                String::new(),
                bytes.len() as u64,
                0,
            );
            if dto.truncated {
                row.truncated += 1;
            }
            if !dto.warnings.is_empty() {
                row.warned += 1;
                row.note(format!("{}: {}", short(path), dto.warnings[0]));
            }

            let failures: Vec<_> = arena.checks().iter().filter(|check| !check.ok).collect();
            if failures.is_empty() {
                row.clean += 1;
            } else {
                row.failed += 1;
                row.note(format!("{}: {}", short(path), failures[0].id));
            }

            if let Some(id) = expected {
                match arena.checks().iter().find(|check| check.id == id) {
                    Some(check) if check.ok => {}
                    Some(check) => {
                        row.failed += 1;
                        row.note(format!(
                            "{}: {id} failed ({})",
                            short(path),
                            check.detail.clone().unwrap_or_default()
                        ));
                    }
                    None => {
                        row.missing += 1;
                        row.note(format!("{}: no {id} check", short(path)));
                    }
                }
            }
        }

        if row.failed > 0 || row.missing > 0 {
            broken += 1;
        }
        println!(
            "{:<5} {:>5} {:>6} {:>5} {:>6} {:>5}  {:<16} {}",
            ext,
            row.files,
            row.clean,
            row.warned,
            row.truncated,
            row.failed + row.missing,
            expected.unwrap_or("- (text)"),
            row.first_problem.unwrap_or_default()
        );
    }

    println!();
    println!(
        "registered but absent from the corpus: {}",
        absent.join(" ")
    );
    println!("formats failing their closure check: {broken}");
    println!("note: `trunc` counts the viewer's node/record ceiling, not a short parse");
    assert_eq!(
        broken, 0,
        "every sampled file of every registered format must pass its closure check"
    );
}

fn short(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn collect(dir: &Path, depth: usize, out: &mut BTreeMap<String, Vec<PathBuf>>) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, depth + 1, out);
        } else if let Some(ext) = path.extension() {
            let ext = ext.to_string_lossy().to_ascii_lowercase();
            out.entry(ext).or_default().push(path);
        }
    }
}
