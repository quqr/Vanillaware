//! Dump the s0 fog table of an mbs plus each primitive's references, to confirm how s0 is used.
//!
//! Usage: cargo run -p formats --example mbs_fog -- <in.mbs> [profile]

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: mbs_fog <in.mbs> [profile]");
        std::process::exit(2);
    }
    let profile = args.get(1).map(|s| s.as_str()).unwrap_or("swi_sent");
    let doc = match formats::mbs::parse_file(Path::new(&args[0]), profile) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("mbs parse failed: {e}");
            std::process::exit(1);
        }
    };

    println!("s0 entries = {}", doc.s0.len());
    for (i, f) in doc.s0.iter().enumerate() {
        match f {
            formats::mbs::v55::FogQuad::One(c) => println!("  s0[{i:3}] One({c})"),
            formats::mbs::v55::FogQuad::Four(c) => {
                println!("  s0[{i:3}] Four({}, {}, {}, {})", c[0], c[1], c[2], c[3])
            }
        }
    }

    // Count the s4 references to s0 and the bits distribution
    let mut one = 0usize;
    let mut four = 0usize;
    let mut white = 0usize;
    for s4 in &doc.s4 {
        let k = s4.s0s1s2.first().copied().unwrap_or(-1);
        if k < 0 {
            continue;
        }
        match doc.s0.get(k as usize) {
            Some(formats::mbs::v55::FogQuad::One(c)) => {
                one += 1;
                if c == "#ffffffff" {
                    white += 1;
                }
            }
            Some(formats::mbs::v55::FogQuad::Four(_)) => four += 1,
            None => {}
        }
    }
    println!("\ns4 references s0: One={one} Four={four}  pure white #ffffffff={white}");

    // bits / blend / attr distribution
    let mut blend = std::collections::BTreeMap::new();
    let mut bits = std::collections::BTreeMap::new();
    let mut colors = std::collections::BTreeMap::new();
    let mut attrs = std::collections::BTreeMap::new();
    for s4 in &doc.s4 {
        *blend.entry(s4.blend).or_insert(0usize) += 1;
        *bits.entry(s4.bits.clone()).or_insert(0usize) += 1;
        *colors.entry(s4.color).or_insert(0usize) += 1;
        *attrs.entry(s4.attr.clone()).or_insert(0usize) += 1;
    }
    println!("s4.blend distribution: {blend:?}");
    println!("s4.bits  distribution: {bits:?}");
    println!("s4.color distribution: {colors:?}");
    println!("s4.attr  distribution: {attrs:?}");

    // Cross table of blend / color / attr against layers
    println!("\ns4 blend x color x attr per layer:");
    for (k, s9) in doc.s9.iter().enumerate() {
        let sa_base = s9.sa.first().copied().unwrap_or(0);
        let sa_count = s9.sa.get(1).copied().unwrap_or(0);
        let mut tab: std::collections::BTreeMap<(i64, i64, String), usize> = Default::default();
        for i in 0..sa_count.max(0) {
            let Some(sa) = doc.sa.get((sa_base + i) as usize) else {
                continue;
            };
            let base = sa.s8.first().copied().unwrap_or(0);
            let Some(s8) = doc.s8.get(base as usize) else {
                continue;
            };
            let Some(s6) = doc.s6.get(s8.s6 as usize) else {
                continue;
            };
            let b = s6.s4.first().copied().unwrap_or(0);
            let c = s6.s4.get(1).copied().unwrap_or(0);
            for j in 0..c.max(0) {
                if let Some(s4) = doc.s4.get((b + j) as usize) {
                    if s4.bits.trim_start_matches("0x") != "1" {
                        continue;
                    }
                    *tab.entry((s4.blend, s4.color, s4.attr.clone()))
                        .or_insert(0) += 1;
                }
            }
        }
        if tab.is_empty() {
            continue;
        }
        println!("  [{k}] {:8}", s9.name);
        for ((bl, co, at), n) in tab {
            println!("        blend={bl} color={co} attr={at:>4}  ×{n}");
        }
    }

    // Per layer: primitive count, s0 references, blend
    for (k, s9) in doc.s9.iter().enumerate() {
        let sa_base = s9.sa.first().copied().unwrap_or(0);
        let sa_count = s9.sa.get(1).copied().unwrap_or(0);
        let mut n = 0usize;
        let mut fogs: std::collections::BTreeMap<String, usize> = Default::default();
        for i in 0..sa_count.max(0) {
            let Some(sa) = doc.sa.get((sa_base + i) as usize) else {
                continue;
            };
            let base = sa.s8.first().copied().unwrap_or(0);
            let Some(s8) = doc.s8.get(base as usize) else {
                continue;
            };
            let Some(s6) = doc.s6.get(s8.s6 as usize) else {
                continue;
            };
            let b = s6.s4.first().copied().unwrap_or(0);
            let c = s6.s4.get(1).copied().unwrap_or(0);
            for j in 0..c.max(0) {
                let Some(s4) = doc.s4.get((b + j) as usize) else {
                    continue;
                };
                n += 1;
                let sk = s4.s0s1s2.first().copied().unwrap_or(-1);
                let desc = match (sk >= 0).then(|| doc.s0.get(sk as usize)).flatten() {
                    Some(formats::mbs::v55::FogQuad::One(c)) => format!("One({c})"),
                    Some(formats::mbs::v55::FogQuad::Four(c)) => {
                        format!("Four({},{},{},{})", c[0], c[1], c[2], c[3])
                    }
                    None => "none".to_string(),
                };
                *fogs.entry(desc).or_insert(0) += 1;
            }
        }
        println!("  [{k}] {:8} quads={n:4} fog={fogs:?}", s9.name);
    }
}
