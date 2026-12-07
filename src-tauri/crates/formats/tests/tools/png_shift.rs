//! Estimate the horizontal shift between two images by cross-correlation (to check that parallax = scrollX * camera offset).
//!
//! Usage: cargo run -p formats --example png_shift -- <a.png> <b.png> [max_dx]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: png_shift <a.png> <b.png> [max_dx]");
        std::process::exit(2);
    }
    let a = image::open(&args[0]).expect("a").to_rgba8();
    let b = image::open(&args[1]).expect("b").to_rgba8();
    let max_dx: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(600);
    let (w, h) = a.dimensions();

    let mut best = (f64::INFINITY, 0i32);
    // Use only the middle 60% of the rows, away from the black bars
    let y0 = h / 5;
    let y1 = h * 4 / 5;

    for dx in -max_dx..=max_dx {
        let mut sum = 0u64;
        let mut cnt = 0u64;
        for y in (y0..y1).step_by(3) {
            for x in (0..w).step_by(3) {
                let sx = x as i32 + dx;
                if sx < 0 || sx >= w as i32 {
                    continue;
                }
                let pa = a.get_pixel(x, y);
                let pb = b.get_pixel(sx as u32, y);
                sum += (pa[0] as i32 - pb[0] as i32).abs() as u64
                    + (pa[1] as i32 - pb[1] as i32).abs() as u64
                    + (pa[2] as i32 - pb[2] as i32).abs() as u64;
                cnt += 1;
            }
        }
        if cnt == 0 {
            continue;
        }
        let score = sum as f64 / cnt as f64;
        if score < best.0 {
            best = (score, dx);
        }
    }
    println!(
        "{} vs {}: best horizontal shift dx = {} px (residual {:.2})",
        args[0], args[1], best.1, best.0
    );
}
