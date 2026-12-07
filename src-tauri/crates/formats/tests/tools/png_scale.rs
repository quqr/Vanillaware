//! Scale a PNG (to shrink preview output).
//!
//! Usage: cargo run -p formats --example png_scale -- <in.png> <out.png> <width>

use image::imageops::FilterType;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        eprintln!("usage: png_scale <in.png> <out.png> <width>");
        std::process::exit(2);
    }
    let w: u32 = args[2].parse().expect("width");
    let img = image::open(&args[0]).expect("open").to_rgba8();
    let (ow, oh) = img.dimensions();
    let h = (oh as f64 * w as f64 / ow as f64).round() as u32;
    let out = image::imageops::resize(&img, w, h, FilterType::Triangle);
    out.save(&args[1]).expect("save");
    println!("{} -> {} {}x{}", args[0], args[1], w, h);
}
