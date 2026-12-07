//! Composite a scene image from the mbs UV / world coordinates and ftx textures (orthographic, still frame).
//!
//! Usage:
//!   cargo run -p formats --example mbs_render -- <in.mbs> <tex0.ftx> [tex1.ftx] <out.png>

use std::path::Path;

use image::{ImageBuffer, Rgba};

struct Quad {
    layer: usize,
    tex: usize,
    uv: [[f32; 2]; 4],
    xy: [[f32; 2]; 4],
    area: f32,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        eprintln!("usage: mbs_render <in.mbs> <tex0.ftx> [tex1.ftx] <out.png>");
        std::process::exit(2);
    }
    let mbs_path = &args[0];
    let out_path = args.last().unwrap();
    let ftx_paths: Vec<String> = args[1..args.len() - 1].to_vec();

    let doc = match formats::mbs::parse_file(Path::new(mbs_path), "swi_sent") {
        Ok(v) => v,
        Err(e) => {
            eprintln!("mbs parse failed: {e}");
            std::process::exit(1);
        }
    };

    // Layer table: non-empty name, valid rect
    let mut layers: Vec<(String, [f32; 4])> = Vec::new();
    for s9 in &doc.s9 {
        if s9.name.trim().is_empty() || s9.rect.len() < 4 {
            continue;
        }
        layers.push((
            s9.name.clone(),
            [s9.rect[0], s9.rect[1], s9.rect[2], s9.rect[3]],
        ));
    }
    println!("layers: {}", layers.len());
    for (i, (n, r)) in layers.iter().enumerate() {
        println!("  [{i}] {n} rect={r:?}");
    }

    // Collect every quad and assign it to a layer by geometric centre
    let mut quads: Vec<Quad> = Vec::new();
    let mut orphan = 0usize;

    // s6 -> s9 mapping: the layer whose rect is nearest
    let mut s6_to_s9: Vec<Option<usize>> = vec![None; doc.s6.len()];
    for (s6i, s6) in doc.s6.iter().enumerate() {
        if s6.rect.len() < 4 {
            continue;
        }
        let mut best: Option<(f32, usize)> = None;
        for (li, (_, r)) in layers.iter().enumerate() {
            let d = (s6.rect[0] - r[0]).abs()
                + (s6.rect[1] - r[1]).abs()
                + (s6.rect[2] - r[2]).abs()
                + (s6.rect[3] - r[3]).abs();
            if best.is_none() || d < best.unwrap().0 {
                best = Some((d, li));
            }
        }
        s6_to_s9[s6i] = best.map(|b| b.1);
    }

    for s4 in &doc.s4 {
        let groups = s4.s0s1s2.len() / 3;
        for g in 0..groups {
            let s1 = s4.s0s1s2[g * 3 + 1] as usize;
            let s2 = s4.s0s1s2[g * 3 + 2] as usize;
            if s1 >= doc.s1.len() || s2 >= doc.s2.len() {
                continue;
            }
            let u = &doc.s1[s1];
            let p = &doc.s2[s2];
            if u.len() < 8 || p.len() < 8 {
                continue;
            }
            let mut uv = [[0.0f32; 2]; 4];
            let mut xy = [[0.0f32; 2]; 4];
            for k in 0..4 {
                uv[k] = [u[k * 2], u[k * 2 + 1]];
                xy[k] = [p[k * 2], p[k * 2 + 1]];
            }
            let area = {
                let mut a = 0.0f32;
                for k in 0..4 {
                    let p1 = xy[k];
                    let p2 = xy[(k + 1) % 4];
                    a += p1[0] * p2[1] - p2[0] * p1[1];
                }
                (a * 0.5).abs()
            };

            // Assignment: the layer with the largest bbox overlap wins; ties go to the smaller layer.
            let qx0 = xy.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min);
            let qx1 = xy.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
            let qy0 = xy.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
            let qy1 = xy.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
            let qa = (qx1 - qx0).max(1.0) * (qy1 - qy0).max(1.0);

            let mut best: Option<(f32, f32, usize)> = None;
            for (li, (_, r)) in layers.iter().enumerate() {
                let (x0, x1) = (r[0].min(r[2]), r[0].max(r[2]));
                let (y0, y1) = (r[1].min(r[3]), r[1].max(r[3]));
                let ox = (qx1.min(x1) - qx0.max(x0)).max(0.0);
                let oy = (qy1.min(y1) - qy0.max(y0)).max(0.0);
                let ratio = (ox * oy) / qa;
                if ratio <= 0.0 {
                    continue;
                }
                let la = (x1 - x0).max(1.0) * (y1 - y0).max(1.0);
                let better = match best {
                    None => true,
                    Some((br, bla, _)) => {
                        ratio > br + 1e-4 || ((ratio - br).abs() <= 1e-4 && la < bla)
                    }
                };
                if better {
                    best = Some((ratio, la, li));
                }
            }
            let layer = best.map(|b| b.2).unwrap_or(0);
            if best.is_none() {
                orphan += 1;
            }
            quads.push(Quad {
                layer,
                tex: s4.tex.max(0) as usize,
                uv,
                xy,
                area,
            });
        }
    }
    println!("quads: {}  orphan: {}", quads.len(), orphan);
    let mut per = vec![0usize; layers.len()];
    for q in &quads {
        if q.layer < per.len() {
            per[q.layer] += 1;
        }
    }
    for (i, (n, _)) in layers.iter().enumerate() {
        println!("  {}: {} quads", n, per[i]);
    }
    // Far layers first, and inside a layer the large areas first
    quads.sort_by(|a, b| {
        a.layer.cmp(&b.layer).then_with(|| {
            b.area
                .partial_cmp(&a.area)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });

    println!("--- top 12 by area ---");
    let mut top: Vec<&Quad> = quads.iter().collect();
    top.sort_by(|a, b| {
        b.area
            .partial_cmp(&a.area)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for q in top.iter().take(12) {
        let x0 = q.xy.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min);
        let x1 = q.xy.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
        let y0 = q.xy.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        let y1 = q.xy.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
        println!(
            "  L{} tex={} area={:.0} x[{:.0},{:.0}] y[{:.0},{:.0}]",
            q.layer, q.tex, q.area, x0, x1, y0, y1
        );
    }

    // Decode textures: every frame of each ftx (tex index = global frame number)
    let mut textures = Vec::new();
    for p in &ftx_paths {
        let info = formats::ftx::probe_file(Path::new(p)).unwrap_or_default();
        for (i, meta) in info.iter().enumerate() {
            match formats::ftx::decode_file_frame(Path::new(p), i) {
                Ok(t) => {
                    println!(
                        "tex[{i}] {} {}x{} {}",
                        t.name,
                        t.width,
                        t.height,
                        meta.format_name()
                    );
                    textures.push(t);
                }
                Err(e) => eprintln!("tex frame {i} of {p} failed: {e}"),
            }
        }
    }
    if textures.is_empty() {
        eprintln!("no texture");
        std::process::exit(1);
    }

    // World bounding box over all quads
    let mut wx0 = f32::INFINITY;
    let mut wx1 = f32::NEG_INFINITY;
    let mut wy0 = f32::INFINITY;
    let mut wy1 = f32::NEG_INFINITY;
    for q in &quads {
        for p in &q.xy {
            wx0 = wx0.min(p[0]);
            wx1 = wx1.max(p[0]);
            wy0 = wy0.min(p[1]);
            wy1 = wy1.max(p[1]);
        }
    }
    println!("world: x {wx0:.0}..{wx1:.0}  y {wy0:.0}..{wy1:.0}");

    // Output size follows the world aspect ratio
    let out_w = 1280u32;
    let out_h = 720u32;
    let scale = 0.85f32;
    let cam_x = (wx0 + wx1) * 0.5;
    let cam_y = (wy0 + wy1) * 0.5;
    println!("output: {out_w}x{out_h} scale={scale} cam=({cam_x:.0},{cam_y:.0})");

    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(out_w, out_h);

    let max_layer: usize = std::env::var("MAX_LAYER")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(usize::MAX);

    for _pass in 0..1 {
        for q in &quads {
            if q.layer > max_layer {
                continue;
            }
            let ti = q.tex.min(textures.len() - 1);
            let tex = &textures[ti];
            let tw = tex.width as f32;
            let th = tex.height as f32;
            let tex_rgba = tex.rgba();

            let sx = |x: f32| (x - cam_x) * scale + out_w as f32 * 0.5;
            let sy = |y: f32| out_h as f32 * 0.5 - (y - cam_y) * scale;

            let sp: Vec<[f32; 2]> = q.xy.iter().map(|p| [sx(p[0]), sy(p[1])]).collect();
            let uv = q.uv;

            for tri in [[0usize, 1, 2], [0, 2, 3]] {
                let (a, b, c) = (tri[0], tri[1], tri[2]);
                let (p0, p1, p2) = (sp[a], sp[b], sp[c]);
                let area = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p2[0] - p0[0]) * (p1[1] - p0[1]);
                if area.abs() < 1e-6 {
                    continue;
                }
                let minx = p0[0].min(p1[0]).min(p2[0]).floor().max(0.0) as u32;
                let maxx = p0[0].max(p1[0]).max(p2[0]).ceil().min(out_w as f32 - 1.0) as u32;
                let miny = p0[1].min(p1[1]).min(p2[1]).floor().max(0.0) as u32;
                let maxy = p0[1].max(p1[1]).max(p2[1]).ceil().min(out_h as f32 - 1.0) as u32;

                for py in miny..=maxy {
                    for px in minx..=maxx {
                        let x = px as f32 + 0.5;
                        let y = py as f32 + 0.5;
                        let w0 = ((p1[0] - x) * (p2[1] - y) - (p2[0] - x) * (p1[1] - y)) / area;
                        let w1 = ((p2[0] - x) * (p0[1] - y) - (p0[0] - x) * (p2[1] - y)) / area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < -0.001 || w1 < -0.001 || w2 < -0.001 {
                            continue;
                        }
                        let u = w0 * uv[a][0] + w1 * uv[b][0] + w2 * uv[c][0];
                        let v = w0 * uv[a][1] + w1 * uv[b][1] + w2 * uv[c][1];
                        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                            continue;
                        }
                        let tx = (u * (tw - 1.0)).clamp(0.0, tw - 1.0) as usize;
                        let ty = (v * (th - 1.0)).clamp(0.0, th - 1.0) as usize;
                        let idx = (ty * tex.width as usize + tx) * 4;
                        if idx + 3 >= tex_rgba.len() {
                            continue;
                        }
                        let sr = tex_rgba[idx] as f32;
                        let sg = tex_rgba[idx + 1] as f32;
                        let sb = tex_rgba[idx + 2] as f32;
                        let sa = tex_rgba[idx + 3] as f32 / 255.0;
                        if sa <= 0.0 {
                            continue;
                        }
                        let dst = canvas.get_pixel_mut(px, py);
                        let inv = 1.0 - sa;
                        dst[0] = (sr * sa + dst[0] as f32 * inv) as u8;
                        dst[1] = (sg * sa + dst[1] as f32 * inv) as u8;
                        dst[2] = (sb * sa + dst[2] as f32 * inv) as u8;
                        dst[3] = 255;
                    }
                }
            }
        }
    }

    canvas.save(out_path).expect("save failed");
    println!("written {out_path}");
}
