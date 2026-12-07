//! Dump the s6 content blocks and their s4 references, to confirm the (base, count) meaning.
//!
//! Usage: cargo run -p formats --example mbs_s6 -- <in.mbs> [tag]

use std::path::Path;

fn main() {
    let mut args = std::env::args().skip(1);
    let input = args.next().expect("usage: mbs_s6 <in.mbs> [tag]");
    let tag = args.next().unwrap_or_else(|| "swi_sent".to_string());

    let doc = match formats::mbs::parse_file(Path::new(&input), &tag) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("parse failed ({tag}): {e}");
            std::process::exit(1);
        }
    };

    println!("s6 count = {}", doc.s6.len());
    for (i, s6) in doc.s6.iter().enumerate() {
        let base = s6.s4.first().copied().unwrap_or(0);
        let count = s6.s4.get(1).copied().unwrap_or(0);
        let s5base = s6.s5.first().copied().unwrap_or(0);
        let s5count = s6.s5.get(1).copied().unwrap_or(0);
        println!(
            "\ns6[{i}] bits={} rect={:?} s4=(base={base},count={count}) s5=({s5base},{s5count})",
            s6.bits, s6.rect
        );
        for k in 0..count.max(0) {
            let idx = base + k;
            match doc.s4.get(idx as usize) {
                Some(s4) => {
                    let s0 = s4.s0s1s2.first().copied().unwrap_or(0);
                    let s1 = s4.s0s1s2.get(1).copied().unwrap_or(0);
                    let s2 = s4.s0s1s2.get(2).copied().unwrap_or(0);
                    let uv_len = doc.s1.get(s1 as usize).map(|v| v.len()).unwrap_or(0);
                    let xy_len = doc.s2.get(s2 as usize).map(|v| v.len()).unwrap_or(0);
                    println!(
                        "   s4[{idx}] tex={} blend={} bits={} s0={s0} s1={s1}(uv len {uv_len}) s2={s2}(xy len {xy_len}) attr={}",
                        s4.tex, s4.blend, s4.bits, s4.attr
                    );
                    if let Some(xy) = doc.s2.get(s2 as usize) {
                        let xs: Vec<String> = xy.iter().map(|v| format!("{v:.0}")).collect();
                        println!("       xy: [{}]", xs.join(","));
                    }
                }
                None => println!("   s4[{idx}] out of range"),
            }
        }
    }
}
