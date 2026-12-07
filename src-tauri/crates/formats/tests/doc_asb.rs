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
#[test]
#[ignore = "requires the local UO corpus"]
fn asb_corpus_parses_to_eof() {
    let dir = corpus(
        "CORPUS_ASB",
        r"F:\Codes\UNICORN OVERLORD\extract\000\Script",
    );
    let files = files(&dir, "asb");
    if files.is_empty() {
        eprintln!("skipped: no .asb under {}", dir.display());
        return;
    }

    let mut failed = 0usize;
    let mut broken_refs = 0usize;
    let mut enums = 0u64;
    let mut functions = 0u64;
    let mut globals = 0u64;
    let mut strings = 0u64;
    for path in &files {
        match document::parse_file(path, None) {
            Ok(arena) if check_ok(&arena, "asb.eof") == Some(true) => {
                enums += arena.sum_field("enums");
                functions += arena.sum_field("functions") + arena.sum_field("globalFuncs");
                globals += arena.sum_field("globals");
                strings += arena.sum_field("strings");
                if check_ok(&arena, "asb.refs") != Some(true) {
                    broken_refs += 1;
                    eprintln!("dangling operands: {}", path.display());
                }
            }
            Ok(_) => {
                failed += 1;
                eprintln!("did not reach EOF: {}", path.display());
            }
            Err(error) => {
                failed += 1;
                eprintln!("parse failed {}: {error}", path.display());
            }
        }
    }
    eprintln!(
        ".asb: {} files, {failed} failed, {broken_refs} dangling; enum {enums} / func {functions} / global {globals} / string {strings}",
        files.len()
    );
    assert_eq!(failed, 0);
    assert_eq!(broken_refs, 0);
}

#[test]
#[ignore = "requires the local UO corpus"]
fn asb_disasm_sample_matches_golden() {
    let path = PathBuf::from(r"F:\Codes\UNICORN OVERLORD\extract\000\Script\CaptureCharacter.asb");
    if !path.is_file() {
        eprintln!("skipped: {} does not exist", path.display());
        return;
    }
    let bytes = std::fs::read(path).unwrap();
    let asm = document::asb::disassemble_file(&bytes, Some(0)).expect("disasm");
    let ops: Vec<&str> = asm.lines.iter().map(|line| line.op.as_str()).collect();
    assert_eq!(
        ops,
        [
            "SUSPEND", "SetV1", "CpyVtoR4", "JLowZ", "SUSPEND", "SUSPEND", "PshC4", "CALLSYS",
            "JMP", "SUSPEND", "RET",
        ]
    );
    assert!(asm.lines.iter().any(|line| line
        .note
        .as_deref()
        .is_some_and(|note| note.contains("Wait"))));

    let pseudo = document::asb::pseudo_file(&bytes, Some(0)).expect("pseudo");
    assert!(pseudo.text.contains("Wait(100)"));
    assert!(pseudo.text.contains("goto L1"));
}

#[test]
#[ignore = "requires the local UO corpus"]
fn bbs_layout_sample_is_nonempty() {
    let dir = corpus(
        "CORPUS_BBS",
        r"F:\Codes\UNICORN OVERLORD\extract\000\BattleBG",
    );
    let files = files(&dir, "bbs");
    let Some(path) = files.first() else {
        eprintln!("skipped: no .bbs under {}", dir.display());
        return;
    };
    let bytes = std::fs::read(path).unwrap();
    let layout = document::bbs::layout(&bytes);
    assert!(layout.bbox.iter().all(|value| value.is_finite()));
    assert!(!layout.objects.is_empty());
    assert!(!layout.mbs_names.is_empty());
}

#[test]
#[ignore = "requires the local UNICORN OVERLORD extraction"]
fn nnd_container_invariants_hold_for_all_files() {
    let root = corpus(
        "UO_EXTRACT",
        r"F:/Codes/UNICORN OVERLORD/extract/000/NodeNetworkData",
    );
    let mut list = Vec::new();
    walk(&root, "nnd", &mut list);
    assert!(!list.is_empty(), "the corpus is empty: {}", root.display());

    let (mut failed, mut with_units, mut with_tail, mut units) = (0, 0, 0, 0u64);
    for path in &list {
        let arena = document::parse_file(path, None).expect("nnd parse");
        for check in arena.checks() {
            if !check.ok {
                failed += 1;
                eprintln!(
                    "failed {}: {} - {:?}",
                    check.id,
                    path.display(),
                    check.detail
                );
            }
        }
        let page = arena.page(0, arena.root(), 0, 100).expect("root page");
        if page
            .items
            .iter()
            .any(|node| node.name.starts_with("Units ("))
        {
            with_units += 1;
        }
        if page
            .items
            .iter()
            .any(|node| node.name.starts_with("Tail ("))
        {
            with_tail += 1;
        }
        units += page
            .items
            .iter()
            .filter(|node| node.name.starts_with("Units ("))
            .count() as u64;
    }

    eprintln!(
        "nnd: {} files, {failed} failed, {with_units} with payload, {with_tail} with tail, {units} payload units",
        list.len()
    );
    assert_eq!(failed, 0);
    assert_eq!(
        with_units,
        list.len(),
        "every file must carry a payload section"
    );
}
