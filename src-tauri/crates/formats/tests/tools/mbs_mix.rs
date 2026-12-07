//! Count the s8 mix modes / step rates, to check which branches of f_700058c0a0 and f_700058e80c are covered.
//!
//! Usage: mbs_mix <in.mbs>

use std::collections::BTreeMap;
use std::path::Path;

fn main() {
    let Some(p) = std::env::args().nth(1) else {
        eprintln!("usage: mbs_mix <in.mbs>");
        return;
    };
    let doc = match formats::mbs::parse_file(Path::new(&p), "swi_sent") {
        Ok(v) => v,
        Err(e) => {
            eprintln!("parse failed: {e}");
            return;
        }
    };
    let mut mix: BTreeMap<i64, usize> = BTreeMap::new();
    let mut rate: BTreeMap<i64, usize> = BTreeMap::new();
    let mut combo: BTreeMap<(i64, i64), usize> = BTreeMap::new();
    for s in &doc.s8 {
        *mix.entry(s.in_s7).or_insert(0) += 1;
        *rate.entry(s.rate).or_insert(0) += 1;
        *combo.entry((s.time, s.rate)).or_insert(0) += 1;
    }
    println!("{p}");
    println!("  s8 total      : {}", doc.s8.len());
    println!("  in_s7 (mix)   : {mix:?}");
    println!("  in_rate (step): {rate:?}");
    let top: Vec<_> = combo.iter().take(12).collect();
    println!("  (time, rate)  : {top:?}");
}
