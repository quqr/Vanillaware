//! Sample one column of a PNG to check whether the output really has horizontal stripes.
//!
//! Usage: cargo run -p formats --example png_col -- <in.png> [x] [y0] [y1]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().expect("usage: png_col <in.png> [x] [y0] [y1]");
    let img = image::open(path).expect("open png").to_rgba8();
    let (w, h) = img.dimensions();
    println!("size {w}x{h}");
    let x: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(w / 2);
    let y0: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let y1: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(h - 1);

    let mut prev: Option<(u8, u8, u8)> = None;
    let mut jumps = 0;
    for y in y0..=y1.min(h - 1) {
        let p = img.get_pixel(x, y);
        let (r, g, b) = (p[0], p[1], p[2]);
        let mark = if let Some(q) = prev {
            let d = (r as i32 - q.0 as i32).abs()
                + (g as i32 - q.1 as i32).abs()
                + (b as i32 - q.2 as i32).abs();
            if d > 30 {
                jumps += 1;
                " <<<"
            } else {
                ""
            }
        } else {
            ""
        };
        println!("y={y:4} R={r:3} G={g:3} B={b:3}{mark}");
        prev = Some((r, g, b));
    }
    println!("jumps: {jumps}");
}
