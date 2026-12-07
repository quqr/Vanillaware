//! Export one frame of an FTEX (.ftx) as a PNG.
//!
//! Usage:
//!   cargo run -p formats --example ftx2png -- <in.ftx> <out.png> [frame]

use image::{ImageBuffer, Rgba};

fn main() {
    let mut args = std::env::args().skip(1);
    let input = args
        .next()
        .expect("usage: ftx2png <in.ftx> <out.png> [frame]");
    let output = args
        .next()
        .expect("usage: ftx2png <in.ftx> <out.png> [frame]");
    let frame: usize = args.next().and_then(|v| v.parse().ok()).unwrap_or(0);

    let path = std::path::Path::new(&input);
    let info = formats::ftx::probe_file(path).expect("probe failed");
    for (i, t) in info.iter().enumerate() {
        println!(
            "  [{i}] {} {}x{} {} channels={}",
            t.name,
            t.width,
            t.height,
            t.format_name(),
            t.channels
        );
    }

    let texture = formats::ftx::decode_file_frame(path, frame).expect("decode failed");
    let (w, h) = (texture.width, texture.height);
    let rgba = texture.rgba();
    println!(
        "decoded frame {frame}: {} {}x{} bytes={}",
        texture.name,
        w,
        h,
        rgba.len()
    );

    let img: ImageBuffer<Rgba<u8>, _> =
        ImageBuffer::from_raw(w, h, rgba).expect("buffer size mismatch");
    img.save(&output).expect("save failed");
    println!("written {output}");
}
