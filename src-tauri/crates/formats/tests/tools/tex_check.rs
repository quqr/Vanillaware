//! Check the per-row brightness of a decoded texture, to tell whether periodic dark rows (stripe source) exist.
//!
//! Usage: cargo run -p formats --example tex_check -- <in.ftx> [page]

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().expect("usage: tex_check <in.ftx> [page]");
    let page: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);

    let t = match formats::ftx::decode_file_frame(Path::new(path), page) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("decode failed: {e}");
            std::process::exit(1);
        }
    };
    let px = t.rgba();
    let (w, h) = (t.width as usize, t.height as usize);
    println!("{} {}x{} channels={}", t.name, w, h, t.channels);

    let mut means = Vec::with_capacity(h);
    for y in 0..h {
        let mut sum = 0u64;
        for x in 0..w {
            let o = (y * w + x) * 4;
            sum += px[o] as u64 + px[o + 1] as u64 + px[o + 2] as u64;
        }
        means.push(sum as f64 / (w as f64 * 3.0));
    }

    // Global mean
    let avg = means.iter().sum::<f64>() / h as f64;
    println!("row mean avg = {avg:.2}");

    // Find the clearly darker rows (< 60% of the global mean)
    let mut dark = Vec::new();
    for (y, &m) in means.iter().enumerate() {
        if m < avg * 0.6 {
            dark.push((y, m));
        }
    }
    println!("dark rows: {} / {h}", dark.len());
    println!(
        "first 40 dark rows: {:?}",
        &dark.iter().take(40).map(|d| d.0).collect::<Vec<_>>()
    );

    // Gap distribution between adjacent dark rows
    if dark.len() > 3 {
        let mut gaps = Vec::new();
        for pair in dark.windows(2) {
            gaps.push(pair[1].0 - pair[0].0);
        }
        let mut counts = std::collections::BTreeMap::new();
        for g in &gaps {
            *counts.entry(*g).or_insert(0usize) += 1;
        }
        println!(
            "dark row gaps: {:?}",
            counts.iter().take(12).collect::<Vec<_>>()
        );
    }

    // Print one sample every 32 rows so the period is visible by eye
    println!("\ny : mean");
    for y in (0..h).step_by(16) {
        println!("{y:5} : {:.1}", means[y]);
    }
}
