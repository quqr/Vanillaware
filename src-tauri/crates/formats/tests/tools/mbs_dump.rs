//! Dump an mbs structure summary, used to pin down where the UV / texture index comes from.
//!
//! Usage:
//!   cargo run -p formats --example mbs_dump -- <in.mbs> [tag] [uv|layers|all]

use std::path::Path;

fn head(v: &[f32], n: usize) -> String {
    v.iter()
        .take(n)
        .map(|x| format!("{x:.3}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn main() {
    let mut args = std::env::args().skip(1);
    let input = args
        .next()
        .expect("usage: mbs_dump <in.mbs> [tag] [uv|layers|all]");
    let tag = args.next().unwrap_or_else(|| "swi_sent".to_string());
    let mode = args.next().unwrap_or_else(|| "all".to_string());

    let doc = match formats::mbs::parse_file(Path::new(&input), &tag) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("parse failed ({tag}): {e}");
            std::process::exit(1);
        }
    };

    println!("tag={} ver={} id3={}", doc.tag, doc.ver, doc.id3);
    println!(
        "counts: s0={} s1={} s2={} s3={} s4={} s5={} s6={} s7={} s8={} s9={} sa={} sb={}",
        doc.s0.len(),
        doc.s1.len(),
        doc.s2.len(),
        doc.s3.len(),
        doc.s4.len(),
        doc.s5.len(),
        doc.s6.len(),
        doc.s7.len(),
        doc.s8.len(),
        doc.s9.len(),
        doc.sa.len(),
        doc.sb.len()
    );

    if mode == "uv" || mode == "all" {
        println!("\n--- S1 (f32 vec) ---");
        for (i, v) in doc.s1.iter().enumerate().take(8) {
            println!("  s1[{i}] len={:3}  [{}]", v.len(), head(v, 12));
        }
        println!("\n--- S2 (f32 vec) ---");
        for (i, v) in doc.s2.iter().enumerate().take(8) {
            println!("  s2[{i}] len={:3}  [{}]", v.len(), head(v, 12));
        }

        for (name, list) in [("s1", &doc.s1), ("s2", &doc.s2)] {
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            let mut total = 0usize;
            let mut in_unit = 0usize;
            for v in list {
                for &x in v {
                    lo = lo.min(x);
                    hi = hi.max(x);
                    total += 1;
                    if (0.0..=1.0).contains(&x) {
                        in_unit += 1;
                    }
                }
            }
            if total > 0 {
                println!(
                    "  {name} range: {lo:.3} .. {hi:.3}  in[0,1]={:.1}%",
                    100.0 * in_unit as f32 / total as f32
                );
            }
        }

        println!("\n--- S4 (tex + s0s1s2 + color) ---");
        for r in doc.s4.iter().take(24) {
            println!(
                "  i={:8} tex={:3} blend={:2} attr={:10} color={:6} s0s1s2={:?} bits={}",
                r.i, r.tex, r.blend, r.attr, r.color, r.s0s1s2, r.bits
            );
        }
    }

    if mode == "layers" || mode == "all" {
        println!("\n--- S9 (name + rect) ---");
        for r in &doc.s9 {
            println!("  i={:6} name={:44} rect={:?}", r.i, r.name, r.rect);
        }
    }
}
