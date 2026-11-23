fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        println!("usage: png_diff <left.png> <right.png>");
        return;
    }
    let left = image::open(&args[0]).expect("left").to_rgba8();
    let right = image::open(&args[1]).expect("right").to_rgba8();
    if left.dimensions() != right.dimensions() {
        println!(
            "size differs: {:?} vs {:?}",
            left.dimensions(),
            right.dimensions()
        );
        return;
    }
    let mut worst = 0i32;
    let mut differing = 0usize;
    let mut over_two = 0usize;
    let mut total = 0i64;
    for (a, b) in left.pixels().zip(right.pixels()) {
        let mut channel_worst = 0i32;
        for c in 0..4 {
            let diff = (a.0[c] as i32 - b.0[c] as i32).abs();
            channel_worst = channel_worst.max(diff);
            total += diff as i64;
        }
        if channel_worst > 0 {
            differing += 1;
        }
        if channel_worst > 2 {
            over_two += 1;
        }
        worst = worst.max(channel_worst);
    }
    let count = (left.width() * left.height()) as f64;
    println!(
        "worst {worst} · mean {:.4} · differing {differing} ({:.2}%) · over 2: {over_two} ({:.2}%)",
        total as f64 / (count * 4.0),
        differing as f64 * 100.0 / count,
        over_two as f64 * 100.0 / count
    );
}
