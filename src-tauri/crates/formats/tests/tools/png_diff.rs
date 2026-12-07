//! Per-pixel mean difference of two PNGs, to verify that animation frames really changed.
//!
//! Usage: cargo run -p formats --example png_diff -- <a.png> <b.png>

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: png_diff <a.png> <b.png>");
        std::process::exit(2);
    }
    let a = image::open(&args[0]).expect("open a").to_rgba8();
    let b = image::open(&args[1]).expect("open b").to_rgba8();
    if a.dimensions() != b.dimensions() {
        eprintln!("size mismatch {:?} vs {:?}", a.dimensions(), b.dimensions());
        std::process::exit(1);
    }
    let (w, h) = a.dimensions();
    let mut sum = 0u64;
    let mut changed = 0u64;
    for y in 0..h {
        for x in 0..w {
            let pa = a.get_pixel(x, y);
            let pb = b.get_pixel(x, y);
            let d = (pa[0] as i32 - pb[0] as i32).abs()
                + (pa[1] as i32 - pb[1] as i32).abs()
                + (pa[2] as i32 - pb[2] as i32).abs();
            sum += d as u64;
            if d > 8 {
                changed += 1;
            }
        }
    }
    let n = (w * h) as u64;
    println!(
        "{} vs {}: mean channel diff {:.2}, changed pixels {:.2}%",
        args[0],
        args[1],
        sum as f64 / (n as f64 * 3.0),
        100.0 * changed as f64 / n as f64
    );
}
