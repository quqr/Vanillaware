//! GSB closure: every file in the corpus must decode from 0x20 to the last byte
//! with no residue, and the header CRC must cover exactly that span.
//!
//! ```text
//! $env:GSB_DIR = "F:/Codes/GrimGrimoire OnceMore/ex"
//! cargo test -p formats --test doc_gsb -- --ignored --nocapture
//! ```

use std::path::{Path, PathBuf};

use formats::document::{self, gsb};

fn collect(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                collect(&path, out, depth - 1);
            }
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("gsb"))
        {
            out.push(path);
        }
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (index, slot) in table.iter_mut().enumerate() {
        let mut crc = index as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
        *slot = crc;
    }
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc = table[((crc ^ byte as u32) & 0xff) as usize] ^ (crc >> 8);
    }
    !crc
}

#[test]
fn synthetic_script_closes() {
    let mut bytes = vec![0u8; 0x20];
    bytes[0] = 0x57;
    bytes[1] = 0x0e;
    bytes[2] = 0x76;
    bytes[3] = 0x63;

    let mut code = Vec::new();
    // 0x8015 with two ints.
    code.extend_from_slice(&0x8015u32.to_le_bytes());
    code.extend_from_slice(&(-3i32).to_le_bytes());
    code.extend_from_slice(&0x110u32.to_le_bytes());
    // 0x8023 "GAFF00": name padded to a multiple of four from strlen+4.
    code.extend_from_slice(&0x8023u32.to_le_bytes());
    code.extend_from_slice(b"GAFF00\0\0");
    // 0x801f with a count of 3 and three values, then two zeros.
    code.extend_from_slice(&0x801fu32.to_le_bytes());
    for value in [3u32, 0x19f104, 0x19f107, 0x19f109, 0, 0] {
        code.extend_from_slice(&value.to_le_bytes());
    }
    // 0x8027 ret, 0xffffffff halt.
    code.extend_from_slice(&0x8027u32.to_le_bytes());
    code.extend_from_slice(&0xffff_ffffu32.to_le_bytes());

    let crc = crc32(&code);
    bytes[8..12].copy_from_slice(&crc.to_le_bytes());
    bytes.extend_from_slice(&code);

    let program = gsb::decode_stream(&bytes);
    assert_eq!(program.error, None);
    assert_eq!(program.len(), 5);
    assert_eq!(program.strings, vec!["GAFF00".to_string()]);

    let arena = document::parse_bytes(&bytes, "gsb", None).expect("gsb parses");
    let doc = arena.doc(0, String::new(), String::new(), String::new(), 0, 0);
    let checks: Vec<&str> = doc
        .checks
        .iter()
        .filter(|check| !check.ok)
        .map(|check| check.id.as_str())
        .collect();
    assert!(checks.is_empty(), "failing checks: {checks:?}");
}

#[test]
fn a_broken_crc_is_reported_but_the_listing_survives() {
    let mut bytes = vec![0u8; 0x20];
    let mut code = Vec::new();
    code.extend_from_slice(&0x8027u32.to_le_bytes());
    code.extend_from_slice(&0xffff_ffffu32.to_le_bytes());
    bytes[8..12].copy_from_slice(&0xdead_beefu32.to_le_bytes());
    bytes.extend_from_slice(&code);

    let arena = document::parse_bytes(&bytes, "gsb", None).expect("gsb parses");
    let doc = arena.doc(0, String::new(), String::new(), String::new(), 0, 0);
    let crc = doc
        .checks
        .iter()
        .find(|check| check.id == "gsb.crc")
        .expect("crc check runs");
    assert!(!crc.ok);
    let closed = doc
        .checks
        .iter()
        .find(|check| check.id == "gsb.closed")
        .expect("closure check runs");
    assert!(closed.ok, "the stream still decodes to the end");
}

#[test]
#[ignore]
fn the_whole_corpus_closes() {
    let dir = std::env::var("GSB_DIR")
        .unwrap_or_else(|_| "F:/Codes/GrimGrimoire OnceMore/ex".to_string());
    let mut files = Vec::new();
    collect(Path::new(&dir), &mut files, 4);
    files.sort();
    assert!(!files.is_empty(), "no .gsb files under {dir}");

    let (mut instructions, mut strings) = (0usize, 0usize);
    let mut versions = std::collections::BTreeMap::new();
    let mut failures = Vec::new();
    for path in &files {
        let bytes = std::fs::read(path).expect("read");
        let program = gsb::decode_stream(&bytes);
        if let Some(error) = &program.error {
            failures.push(format!("{}: {error}", path.display()));
            continue;
        }
        let last = u32::from_le_bytes(bytes[bytes.len() - 4..].try_into().unwrap());
        if last != 0xffff_ffff {
            failures.push(format!("{}: no halt terminator", path.display()));
        }
        let stored = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
        if stored != crc32(&bytes[0x20..]) {
            failures.push(format!("{}: crc mismatch", path.display()));
        }
        instructions += program.len();
        strings += program.strings.len();
        *versions.entry(bytes[0] & 0xff).or_insert(0usize) += 1;
    }

    println!("files {}", files.len());
    println!("instructions {instructions}");
    println!("strings {strings}");
    println!("version bytes {versions:?}");
    assert!(failures.is_empty(), "failures: {failures:#?}");
}
