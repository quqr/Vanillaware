//! Trace the layer chain of an mbs: S9(name) -> sa -> s8 -> s6 -> s4 -> s1(UV)/s2(xy).
//!
//! Usage:
//!   cargo run -p formats --example mbs_quads -- <in.mbs> [tag] [trace|quads|s4]

use std::path::Path;

fn print_quad(doc: &formats::mbs::V55, s4i: usize, tag: &str) {
    let s4 = &doc.s4[s4i];
    let group = s4.s0s1s2.len() / 3;
    for g in 0..group {
        let s1 = s4.s0s1s2[g * 3 + 1] as usize;
        let s2 = s4.s0s1s2[g * 3 + 2] as usize;
        if s1 >= doc.s1.len() || s2 >= doc.s2.len() {
            continue;
        }
        let uv: Vec<String> = doc.s1[s1]
            .iter()
            .take(8)
            .map(|v| format!("{v:.3}"))
            .collect();
        let xy: Vec<String> = doc.s2[s2]
            .iter()
            .take(8)
            .map(|v| format!("{v:.0}"))
            .collect();
        println!(
            "      {tag} s4[{s4i}] g{g} tex={} uv=[{}] xy=[{}]",
            s4.tex,
            uv.join(","),
            xy.join(",")
        );
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let input = args
        .next()
        .expect("usage: mbs_quads <in.mbs> [tag] [trace|quads|s4]");
    let tag = args.next().unwrap_or_else(|| "swi_sent".to_string());
    let mode = args.next().unwrap_or_else(|| "trace".to_string());

    let doc = match formats::mbs::parse_file(Path::new(&input), &tag) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("parse failed: {e}");
            std::process::exit(1);
        }
    };

    for (si, s9) in doc.s9.iter().enumerate() {
        if s9.name.trim().is_empty() {
            continue;
        }
        println!(
            "\nS9[{si}] {:8} rect=[{:.1},{:.1},{:.1},{:.1}] sa={:?}",
            s9.name,
            s9.rect.first().copied().unwrap_or(0.0),
            s9.rect.get(1).copied().unwrap_or(0.0),
            s9.rect.get(2).copied().unwrap_or(0.0),
            s9.rect.get(3).copied().unwrap_or(0.0),
            s9.sa
        );

        if mode == "trace" {
            for &ai in &s9.sa {
                let ai = ai as usize;
                if ai >= doc.sa.len() {
                    continue;
                }
                println!("    sa[{ai}] s8={:?}", doc.sa[ai].s8);
                for &s8i in doc.sa[ai].s8.iter().take(3) {
                    let s8i = s8i as usize;
                    if s8i >= doc.s8.len() {
                        continue;
                    }
                    let s8 = &doc.s8[s8i];
                    let s6i = s8.s6 as usize;
                    if s6i < doc.s6.len() {
                        let s6 = &doc.s6[s6i];
                        println!(
                            "      s8[{s8i}] time={:3} s6={:3} rect={:?} s4={:?}",
                            s8.time, s8.s6, s6.rect, s6.s4
                        );
                    }
                }
            }
            continue;
        }

        // Find the s6 whose rect is closest to this S9
        let mut best: Option<(f32, usize, usize)> = None;
        for &ai in &s9.sa {
            let ai = ai as usize;
            if ai >= doc.sa.len() {
                continue;
            }
            for &s8i in &doc.sa[ai].s8 {
                let s8i = s8i as usize;
                if s8i >= doc.s8.len() {
                    continue;
                }
                let s6i = doc.s8[s8i].s6 as usize;
                if s6i >= doc.s6.len() {
                    continue;
                }
                let r = &doc.s6[s6i].rect;
                if r.len() < 4 {
                    continue;
                }
                let d = (r[0] - s9.rect[0]).abs()
                    + (r[1] - s9.rect[1]).abs()
                    + (r[2] - s9.rect[2]).abs()
                    + (r[3] - s9.rect[3]).abs();
                if best.is_none() || d < best.unwrap().0 {
                    best = Some((d, s6i, s8i));
                }
            }
        }

        if let Some((d, s6i, s8i)) = best {
            println!(
                "    MATCH s6[{s6i}] via s8[{s8i}] dist={d:.1} rect={:?}",
                doc.s6[s6i].rect
            );
            for &s4i in &doc.s6[s6i].s4 {
                print_quad(&doc, s4i as usize, "Q");
            }
        }
    }
}
