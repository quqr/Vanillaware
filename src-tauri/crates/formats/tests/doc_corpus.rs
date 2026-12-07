//! ```text
//! cargo test -p formats --test doc_corpus -- --ignored --nocapture
//! ```

use std::path::{Path, PathBuf};

use formats::document;

fn corpus(env: &str, fallback: &str) -> PathBuf {
    std::env::var(env)
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(fallback))
}

fn files(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    read.flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|value| value.eq_ignore_ascii_case(ext))
        })
        .collect()
}

fn walk(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, ext, out);
        } else if path
            .extension()
            .is_some_and(|value| value.eq_ignore_ascii_case(ext))
        {
            out.push(path);
        }
    }
}

fn check_ok(arena: &document::DocArena, check: &str) -> Option<bool> {
    arena
        .doc(0, String::new(), String::new(), String::new(), 0, 0)
        .checks
        .iter()
        .find(|item| item.id == check)
        .map(|item| item.ok)
}

fn assert_corpus(ext: &str, ids: &[&str]) {
    let root = corpus("CORPUS_13", r"F:\Codes\13\13rim ex\EX DATA");
    let mut files = Vec::new();
    walk(&root, ext, &mut files);
    if files.is_empty() {
        eprintln!("skipped: no .{ext} under {}", root.display());
        return;
    }

    let mut failed = 0;
    for path in &files {
        let arena = document::parse_file(path, None).expect("doc parse");
        for id in ids {
            if check_ok(&arena, id) == Some(false) {
                failed += 1;
                eprintln!("{} failed {}: {}", path.display(), id, path.display());
                break;
            }
        }
    }
    eprintln!(".{ext}: {} files, {failed} failed", files.len());
    assert_eq!(failed, 0);
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn fms_corpus_is_closed() {
    assert_corpus("fms", &["fms.trailer", "fms.payload"]);
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn rsc_corpus_is_closed() {
    assert_corpus("rsc", &["rsc.table", "rsc.payloadStart"]);
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn otm_corpus_is_closed() {
    assert_corpus(
        "otm",
        &[
            "otm.magic",
            "otm.size",
            "otm.offB",
            "otm.offC",
            "otm.sections",
        ],
    );
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn mpd_corpus_is_closed() {
    assert_corpus(
        "mpd",
        &["mpd.magic", "mpd.size", "mpd.payload", "mpd.offset"],
    );
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn ctb_corpus_is_closed() {
    assert_corpus(
        "ctb",
        &[
            "ctb.clips",
            "ctb.sec1",
            "ctb.sec2",
            "ctb.sec3",
            "ctb.sec4",
            "ctb.sec5",
            "ctb.sec6",
        ],
    );
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn fmd_corpus_is_closed() {
    assert_corpus("fmd", &["fmd.closed", "fmd.versionGate"]);
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn fsb_corpus_is_closed() {
    assert_corpus("fsb", &["fsb.closed", "fsb.sequence", "fsb.version"]);
}

#[test]
#[ignore = "requires the local UO corpus"]
fn bbs_corpus_is_closed() {
    let dir = corpus(
        "CORPUS_BBS",
        r"F:\Codes\UNICORN OVERLORD\extract\000\BattleBG",
    );
    let files = files(&dir, "bbs");
    if files.is_empty() {
        eprintln!("skipped: {} has no .bbs", dir.display());
        return;
    }

    let mut failed = 0;
    for path in &files {
        let arena = document::parse_file(path, None).expect("bbs parse");
        if check_ok(&arena, "bbs.closed") != Some(true) {
            failed += 1;
            eprintln!("not closed: {}", path.display());
        }
    }
    eprintln!("bbs: {} files, {failed} failed", files.len());
    assert_eq!(failed, 0);
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn osb_corpus_is_closed() {
    let dir = corpus("CORPUS_OSB", r"F:\Codes\13\13rim ex\EX DATA\Stage");
    let files = files(&dir, "osb");
    if files.is_empty() {
        eprintln!("skipped: {} has no .osb", dir.display());
        return;
    }

    let mut failed = 0;
    for path in &files {
        let arena = document::parse_file(path, None).expect("osb parse");
        if check_ok(&arena, "osb.closed") != Some(true) {
            failed += 1;
            eprintln!("not closed: {}", path.display());
        }
    }
    eprintln!("osb: {} files, {failed} failed", files.len());
    assert_eq!(failed, 0);
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn scb_corpus_is_closed() {
    let roots = [
        corpus("CORPUS_13", r"F:\Codes\13\13rim ex\EX DATA"),
        PathBuf::from(r"F:\Codes\13\13rim dlc ex"),
        PathBuf::from(r"F:\Codes\13\13rim dlc2 ex"),
    ];

    let mut scb = Vec::new();
    for root in &roots {
        walk(root, "scb", &mut scb);
    }
    if scb.is_empty() {
        eprintln!("skipped: no .scb under any of the three roots");
        return;
    }

    let mut failed = 0;
    for path in &scb {
        let arena = document::parse_file(path, None).expect("scb parse");
        if check_ok(&arena, "scb.eof") != Some(true) {
            failed += 1;
            eprintln!("not closed: {}", path.display());
        }
    }
    eprintln!("scb: {} files, {failed} failed", scb.len());
    assert_eq!(failed, 0);
}
