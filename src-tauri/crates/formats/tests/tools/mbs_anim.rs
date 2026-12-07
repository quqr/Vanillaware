//! Dump the mbs animation chain: s9 -> sa -> s8(time/s7/s6) -> s7(move/rotate/scale).
//!
//! Usage:
//!   cargo run -p formats --example mbs_anim -- <in.mbs> [tag] [layer_index]

use std::path::Path;

fn f3(v: &[f32]) -> String {
    v.iter()
        .take(3)
        .map(|x| format!("{x:.2}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn main() {
    let mut args = std::env::args().skip(1);
    let input = args.next().expect("usage: mbs_anim <in.mbs> [tag] [layer]");
    let tag = args.next().unwrap_or_else(|| "swi_sent".to_string());
    let want: Option<usize> = args.next().and_then(|s| s.parse().ok());

    let doc = match formats::mbs::parse_file(Path::new(&input), &tag) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("parse failed ({tag}): {e}");
            std::process::exit(1);
        }
    };

    println!(
        "counts: s4={} s6={} s7={} s8={} s9={} sa={}",
        doc.s4.len(),
        doc.s6.len(),
        doc.s7.len(),
        doc.s8.len(),
        doc.s9.len(),
        doc.sa.len()
    );

    for (s9k, s9) in doc.s9.iter().enumerate() {
        if let Some(w) = want {
            if w != s9k {
                continue;
            }
        }
        let sa_base = doc.s9[s9k].sa.first().copied().unwrap_or(0);
        let sa_count = doc.s9[s9k].sa.get(1).copied().unwrap_or(0);
        println!(
            "\n=== s9[{s9k}] {:?} rect={:?} sa=({sa_base},{sa_count}) ===",
            s9.name, s9.rect
        );

        for i in 0..sa_count.max(0) {
            let sak = sa_base + i;
            let Some(sa) = doc.sa.get(sak as usize) else {
                println!("  sa[{sak}] out of range");
                continue;
            };
            let base = sa.s8.first().copied().unwrap_or(0);

            // Walk the timeline with the loop bit of s8 (same as sas8_loop in quad.rs)
            let mut seq = Vec::new();
            let mut step: i64 = 0;
            loop {
                let key = base + step;
                if key < 0 {
                    break;
                }
                let Some(s8) = doc.s8.get(key as usize) else {
                    break;
                };
                seq.push((key, s8));
                let flags = u64::from_str_radix(s8.bits.trim_start_matches("0x"), 16).unwrap_or(0);
                if flags & 0x04 != 0 {
                    step = s8.loop_;
                } else if flags & 0x800 != 0 {
                    break;
                } else {
                    step += 1;
                }
                if seq.len() > 200 {
                    break;
                }
            }

            println!("  sa[{sak}] s8_base={base} frames={}", seq.len());
            println!(
                "    {:>5} {:>6} {:>4} {:>4} {:>5} {:>6}  {:14} {:14} {:12}  {:10} {:>7}",
                "s8",
                "time",
                "s6",
                "s7",
                "loop",
                "flags",
                "move",
                "rotate",
                "scale",
                "fog",
                "s6rect"
            );
            for (k, s8) in seq.iter().take(30) {
                let flags = u64::from_str_radix(s8.bits.trim_start_matches("0x"), 16).unwrap_or(0);
                let (mv, rot, sc, fog) = match doc.s7.get(s8.s7 as usize) {
                    Some(s7) => (
                        f3(&s7.move_),
                        f3(&s7.rotate),
                        s7.scale
                            .iter()
                            .take(2)
                            .map(|x| format!("{x:.2}"))
                            .collect::<Vec<_>>()
                            .join(","),
                        s7.fog.clone(),
                    ),
                    None => ("-".into(), "-".into(), "-".into(), "-".into()),
                };
                let rect = doc
                    .s6
                    .get(s8.s6 as usize)
                    .map(|s6| {
                        s6.rect
                            .iter()
                            .take(4)
                            .map(|x| format!("{x:.0}"))
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                    .unwrap_or_default();
                println!(
                    "    {:>5} {:>6} {:>4} {:>4} {:>5} {:>6}  {:14} {:14} {:12}  {:10} {:>7}",
                    k,
                    s8.time,
                    s8.s6,
                    s8.s7,
                    s8.loop_,
                    format!("{flags:x}"),
                    mv,
                    rot,
                    sc,
                    fog,
                    rect
                );
            }
        }
    }
}
