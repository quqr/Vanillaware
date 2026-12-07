//! Composite a scene image through the real mbs animation chain.
//!
//! Chain (per s6_loop / sas8_loop / q3d_sas8s9_loop in src/mbs/quad.rs):
//!   s9(layer) -> sa[](bones) -> s8[](timeline frames) -> { s7(transform), s6(content) }
//!   s6.s4 = [base, count] -> s4[] -> s0s1s2 = [s0(fog), s1(UV), s2(world xy)]
//!   Each primitive goes through the s7 matrix first, then draws with the texture page named by s4.tex.
//!
//! Usage:
//!   cargo run -p formats --example mbs_render2 -- <in.mbs> <tex.ftx> <out.png> [frame]

use std::path::Path;

use image::{ImageBuffer, Rgba};

struct Quad {
    layer: usize,
    tex: usize,
    uv: [[f32; 2]; 4],
    xy: [[f32; 2]; 4],
    /// RGBA modulation from s7.fog (#RRGGBBAA). #ffffffff means no modulation.
    tint: [f32; 4],
    /// s4.blend: 0 = normal alpha blend, 1 = additive blend (glow / light elements)
    additive: bool,
}

/// Parse "#rrggbbaa".
fn parse_color(s: &str) -> [f32; 4] {
    let h = s.trim_start_matches('#');
    if h.len() < 6 {
        return [1.0; 4];
    }
    let get = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(255) as f32 / 255.0;
    let a = if h.len() >= 8 { get(6) } else { 1.0 };
    [get(0), get(2), get(4), a]
}

struct Tex {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

fn flags_of(bits: &str) -> u64 {
    u64::from_str_radix(bits.trim_start_matches("0x"), 16).unwrap_or(0)
}

/// Expand one bone timeline with the loop/last bits of s8 (same as sas8_loop in quad.rs).
fn timeline(doc: &formats::mbs::V55, base: i64) -> Vec<usize> {
    let mut out = Vec::new();
    let mut step: i64 = 0;
    loop {
        let key = base + step;
        if key < 0 {
            break;
        }
        let Some(s8) = doc.s8.get(key as usize) else {
            break;
        };
        out.push(key as usize);
        let flags = flags_of(&s8.bits);
        if flags & 0x04 != 0 {
            step = s8.loop_;
        } else if flags & 0x800 != 0 {
            break;
        } else {
            step += 1;
        }
        if out.len() > 4096 {
            break;
        }
    }
    out
}

/// Walk the timeline by accumulating s8.time and return (first frame, last frame, blend factor).
fn sample_at(doc: &formats::mbs::V55, seq: &[usize], t: f64) -> (usize, usize, f32) {
    let durs: Vec<f64> = seq
        .iter()
        .map(|&k| (doc.s8[k].time.max(1)) as f64)
        .collect();
    let total: f64 = durs.iter().sum();
    if total <= 0.0 {
        return (0, 0, 0.0);
    }
    let tt = t.rem_euclid(total);
    let mut acc = 0.0;
    for (k, &d) in durs.iter().enumerate() {
        if tt < acc + d {
            let u = ((tt - acc) / d) as f32;
            let next = (k + 1).min(seq.len() - 1);
            return (k, next, u);
        }
        acc += d;
    }
    (seq.len() - 1, seq.len() - 1, 0.0)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        eprintln!("usage: mbs_render2 <in.mbs> <tex.ftx> <out.png> [frame]");
        std::process::exit(2);
    }
    let mbs_path = &args[0];
    let ftx_path = &args[1];
    let out_path = &args[2];
    // 4th argument: frame index; or "t:ms" for a time point (accumulate s8.time and interpolate)
    let arg3 = args.get(3);
    let (frame, time_arg): (usize, Option<f64>) = match arg3 {
        Some(s) if s.starts_with("t:") => (
            0,
            Some(s[2..].parse::<f64>().unwrap_or(0.0)),
        ),
        Some(s) => (s.parse().unwrap_or(0), None),
        None => (0, None),
    };
    // Optional: layer range, e.g. "3" renders layer 3 only, "0-3" renders layers 0..=3
    let range: Option<(usize, usize)> = args.get(4).and_then(|s| {
        if let Some((a, b)) = s.split_once('-') {
            Some((a.parse().ok()?, b.parse().ok()?))
        } else {
            let n: usize = s.parse().ok()?;
            Some((0, n))
        }
    });
    // Optional: flip the v axis of the UVs
    let flip_v = args.get(5).map(|s| s == "flipv").unwrap_or(false);
    // Optional: camera offset and per-layer parallax factors (the scrollX of the OSB lane)
    //   e.g. "cam:400" and "par:0.18,0.30,0.22,0.26,0.18,0.03,0.49"
    let mut cam: f32 = 0.0;
    let mut par: Vec<f32> = Vec::new();
    for a in &args {
        if let Some(v) = a.strip_prefix("cam:") {
            cam = v.parse().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("par:") {
            par = v
                .split(',')
                .filter_map(|s| s.trim().parse::<f32>().ok())
                .collect();
        }
    }
    if cam != 0.0 {
        println!("camera offset cam={cam}  parallax={par:?}");
    }

    let doc = match formats::mbs::parse_file(Path::new(mbs_path), "swi_sent") {
        Ok(v) => v,
        Err(e) => {
            eprintln!("mbs parse failed: {e}");
            std::process::exit(1);
        }
    };

    // Texture pages
    let pages = match formats::ftx::decode_file(Path::new(ftx_path)) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("ftx decode failed: {e}");
            std::process::exit(1);
        }
    };
    let mut texs: Vec<Tex> = Vec::new();
    for p in &pages {
        println!("tex page {:?} {}x{} ch={}", p.name, p.width, p.height, p.channels);
        texs.push(Tex {
            w: p.width,
            h: p.height,
            px: p.rgba(),
        });
    }

    // Build the draw list
    let mut quads: Vec<Quad> = Vec::new();
    let mut stats: Vec<(String, usize, usize)> = Vec::new();

    for (s9k, s9) in doc.s9.iter().enumerate() {
        if let Some((lo, hi)) = range {
            if s9k < lo || s9k > hi {
                continue;
            }
        }
        let sa_base = s9.sa.first().copied().unwrap_or(0);
        let sa_count = s9.sa.get(1).copied().unwrap_or(0);
        let mut layer_quads = 0usize;

        for i in 0..sa_count.max(0) {
            let sak = sa_base + i;
            let Some(sa) = doc.sa.get(sak as usize) else {
                continue;
            };
            let base = sa.s8.first().copied().unwrap_or(0);
            let seq = timeline(&doc, base);
            if seq.is_empty() {
                continue;
            }

            // Keyframe sampling: by default the discrete frame index; with a time, accumulate s8.time
            // to find the interval and interpolate s7 move/rotate/scale/fog linearly.
            let (ia, ib, u) = match time_arg {
                Some(t) => sample_at(&doc, &seq, t),
                None => {
                    let k = frame.min(seq.len() - 1);
                    (k, k, 0.0f32)
                }
            };
            let s8 = &doc.s8[seq[ia]];
            let flags = flags_of(&s8.bits);

            let (Some(s7a), Some(s7b)) = (
                doc.s7.get(s8.s7 as usize),
                doc.s8
                    .get(seq[ib])
                    .and_then(|b| doc.s7.get(b.s7 as usize)),
            ) else {
                continue;
            };

            // Interpolate the s7 components (the engine mixes 8 floats + 4 fog bytes as LINEAR)
            let lerp = |a: f32, b: f32| a + (b - a) * u;
            let mv: Vec<f32> = (0..3)
                .map(|i| {
                    lerp(
                        *s7a.move_.get(i).unwrap_or(&0.0),
                        *s7b.move_.get(i).unwrap_or(&0.0),
                    )
                })
                .collect();
            let rt: Vec<f32> = (0..3)
                .map(|i| {
                    lerp(
                        *s7a.rotate.get(i).unwrap_or(&0.0),
                        *s7b.rotate.get(i).unwrap_or(&0.0),
                    )
                })
                .collect();
            let sc: Vec<f32> = (0..2)
                .map(|i| {
                    lerp(
                        *s7a.scale.get(i).unwrap_or(&1.0),
                        *s7b.scale.get(i).unwrap_or(&1.0),
                    )
                })
                .collect();

            let m = formats::mbs::matrix::s7_matrix(
                &mv,
                &rt,
                &sc,
                flags & 0x01 != 0,
                flags & 0x02 != 0,
            );
            let (m0, m1, m3, m4, m5, m7) = if m.is_empty() {
                (1.0f64, 0.0, 0.0, 0.0, 1.0, 0.0)
            } else {
                (m[0], m[1], m[3], m[4], m[5], m[7])
            };

            // s6 -> s4 interval (the content comes from the first frame of the interval)
            let Some(s6) = doc.s6.get(s8.s6 as usize) else {
                continue;
            };
            let ca = parse_color(&s7a.fog);
            let cb = parse_color(&s7b.fog);
            let tint = [
                lerp(ca[0], cb[0]),
                lerp(ca[1], cb[1]),
                lerp(ca[2], cb[2]),
                lerp(ca[3], cb[3]),
            ];
            let s4_base = s6.s4.first().copied().unwrap_or(0);
            let s4_count = s6.s4.get(1).copied().unwrap_or(0);

            for k in 0..s4_count.max(0) {
                let Some(s4) = doc.s4.get((s4_base + k) as usize) else {
                    continue;
                };
                // s4.bits 0x02 is the skip bit (same as s4_flags('skip') in quad.rs)
                let s4_flags = flags_of(&s4.bits);
                if s4_flags & 0x02 != 0 {
                    continue;
                }
                let s1k = s4.s0s1s2.get(1).copied().unwrap_or(-1);
                let s2k = s4.s0s1s2.get(2).copied().unwrap_or(-1);
                let (Some(uv_src), Some(xy_src)) = (
                    (s1k >= 0).then(|| doc.s1.get(s1k as usize)).flatten(),
                    (s2k >= 0).then(|| doc.s2.get(s2k as usize)).flatten(),
                ) else {
                    continue;
                };
                if uv_src.len() < 8 || xy_src.len() < 8 {
                    continue;
                }
                let mut uv = [[0.0f32; 2]; 4];
                let mut xy = [[0.0f32; 2]; 4];
                // Parallax: when the camera moves right by cam, this layer shifts back by the factor
                let pf = par.get(s9k).copied().unwrap_or(1.0);
                let shift = -cam * pf;
                for v in 0..4 {
                    uv[v] = [uv_src[v * 2], uv_src[v * 2 + 1]];
                    let x = xy_src[v * 2] as f64;
                    let y = xy_src[v * 2 + 1] as f64;
                    xy[v] = [
                        (m0 * x + m1 * y + m3) as f32 + shift,
                        (m4 * x + m5 * y + m7) as f32,
                    ];
                }
                let tex = s4.tex.max(0) as usize;
                if tex >= texs.len() {
                    continue;
                }
                if s9k >= 4 {
                    println!(
                        "    L{s9k} sa{sak} s4bits={} blend={} attr={} color={} tex={tex}",
                        s4.bits, s4.blend, s4.attr, s4.color
                    );
                }
                quads.push(Quad {
                    layer: s9k,
                    tex,
                    uv,
                    xy,
                    tint,
                    additive: s4.blend == 1,
                });
                layer_quads += 1;
            }
        }
        stats.push((s9.name.clone(), sa_count.max(0) as usize, layer_quads));
    }

    println!("\nDraw list (in layer order):");
    for (n, sa, q) in &stats {
        println!("  {n:10} bones={sa:2} quads={q:4}");
    }
    println!("Total quads: {}", quads.len());

    // Per-quad detail
    for q in &quads {
        let (mut u0, mut u1, mut v0, mut v1) = (1.0f32, 0.0f32, 1.0f32, 0.0f32);
        let (mut x0q, mut x1q, mut y0q, mut y1q) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for v in 0..4 {
            u0 = u0.min(q.uv[v][0]);
            u1 = u1.max(q.uv[v][0]);
            v0 = v0.min(q.uv[v][1]);
            v1 = v1.max(q.uv[v][1]);
            x0q = x0q.min(q.xy[v][0]);
            x1q = x1q.max(q.xy[v][0]);
            y0q = y0q.min(q.xy[v][1]);
            y1q = y1q.max(q.xy[v][1]);
        }
        // Mean alpha over this UV region
        let tex = &texs[q.tex];
        let mut asum = 0u64;
        let mut cnt = 0u64;
        let mut amin = 255u8;
        let mut amax = 0u8;
        let ux0 = ((u0 * tex.w as f32) as u32).min(tex.w - 1);
        let ux1 = ((u1 * tex.w as f32) as u32).min(tex.w - 1);
        let vy0 = ((v0 * tex.h as f32) as u32).min(tex.h - 1);
        let vy1 = ((v1 * tex.h as f32) as u32).min(tex.h - 1);
        for y in (vy0..=vy1).step_by(((vy1 - vy0) / 8).max(1) as usize) {
            for x in (ux0..=ux1).step_by(((ux1 - ux0) / 8).max(1) as usize) {
                let a = tex.px[((y * tex.w + x) * 4 + 3) as usize];
                asum += a as u64;
                cnt += 1;
                amin = amin.min(a);
                amax = amax.max(a);
            }
        }
        println!(
            "  L{} tex={} uv=[{u0:.3},{v0:.3}]-[{u1:.3},{v1:.3}] xy=[{x0q:.0},{y0q:.0}]-[{x1q:.0},{y1q:.0}] tint={:?} alpha avg={:.0} min={amin} max={amax}",
            q.layer,
            q.tex,
            q.tint,
            if cnt > 0 { asum as f64 / cnt as f64 } else { 0.0 }
        );
    }

    // Viewport: the game is 1280x720 with the origin at the centre
    let vw = 1280.0f32;
    let vh = 720.0f32;
    let (x0, x1) = (-vw * 0.5, vw * 0.5);
    let (y0, y1) = (-vh * 0.5, vh * 0.5);
    let out_w = 1280u32;
    let out_h = 720u32;

    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_pixel(out_w, out_h, Rgba([0, 0, 0, 255]));

    for q in &quads {
        let tex = &texs[q.tex];
        // Two triangles
        for tri in [[0usize, 1, 2], [0, 2, 3]] {
            let (a, b, c) = (tri[0], tri[1], tri[2]);
            // All f64: world coordinates reach +-2000 and an f32 cross product loses whole rows (horizontal stripes)
            let pa = [q.xy[a][0] as f64, q.xy[a][1] as f64];
            let pb = [q.xy[b][0] as f64, q.xy[b][1] as f64];
            let pc = [q.xy[c][0] as f64, q.xy[c][1] as f64];
            let minx = pa[0].min(pb[0]).min(pc[0]).floor().max(x0 as f64) as i32;
            let maxx = pa[0].max(pb[0]).max(pc[0]).ceil().min(x1 as f64) as i32;
            let miny = pa[1].min(pb[1]).min(pc[1]).floor().max(y0 as f64) as i32;
            let maxy = pa[1].max(pb[1]).max(pc[1]).ceil().min(y1 as f64) as i32;
            let area = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pc[0] - pa[0]) * (pb[1] - pa[1]);
            if area.abs() < 1e-12 {
                continue;
            }
            let eps = area.abs() * 1e-9;
            for py in miny..=maxy {
                for px in minx..=maxx {
                    let (fx, fy) = (px as f64 + 0.5, py as f64 + 0.5);
                    let w0 = ((pb[0] - fx) * (pc[1] - fy) - (pc[0] - fx) * (pb[1] - fy)) / area;
                    let w1 = ((pc[0] - fx) * (pa[1] - fy) - (pa[0] - fx) * (pc[1] - fy)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 {
                        continue;
                    }
                    let _ = eps;
                    let u = (w0 * q.uv[a][0] as f64
                        + w1 * q.uv[b][0] as f64
                        + w2 * q.uv[c][0] as f64) as f32;
                    let mut v = (w0 * q.uv[a][1] as f64
                        + w1 * q.uv[b][1] as f64
                        + w2 * q.uv[c][1] as f64) as f32;
                    if flip_v {
                        v = 1.0 - v;
                    }
                    if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                        continue;
                    }
                    let tx = ((u * tex.w as f32) as u32).min(tex.w - 1);
                    let ty = ((v * tex.h as f32) as u32).min(tex.h - 1);
                    let o = ((ty * tex.w + tx) * 4) as usize;
                    let sr = tex.px[o] as f32 * q.tint[0];
                    let sg = tex.px[o + 1] as f32 * q.tint[1];
                    let sb = tex.px[o + 2] as f32 * q.tint[2];
                    let sa = tex.px[o + 3] as f32 / 255.0 * q.tint[3];
                    if sa <= 0.003 {
                        continue;
                    }
                    // Screen space: x right, y down (the mbs world y points the same way as the screen)
                    // Note: this must use f64 + round. With f32 the rounding of (py-y0)/vh*out_h
                    // puts adjacent world rows on one screen row, leaving whole rows unwritten (horizontal black stripes).
                    let dx = (((px as f64 - x0 as f64) / vw as f64) * out_w as f64).round() as i32;
                    let dy = (((py as f64 - y0 as f64) / vh as f64) * out_h as f64).round() as i32;
                    if !(0..out_w as i32).contains(&dx) || !(0..out_h as i32).contains(&dy) {
                        continue;
                    }
                    let dst = canvas.get_pixel_mut(dx as u32, dy as u32);
                    let dr = dst[0] as f32;
                    let dg = dst[1] as f32;
                    let db = dst[2] as f32;
                    if q.additive {
                        // Additive: bright areas get brighter, black areas are untouched (glow / light)
                        dst[0] = (dr + sr * sa).clamp(0.0, 255.0) as u8;
                        dst[1] = (dg + sg * sa).clamp(0.0, 255.0) as u8;
                        dst[2] = (db + sb * sa).clamp(0.0, 255.0) as u8;
                    } else {
                        dst[0] = (sr * sa + dr * (1.0 - sa)).clamp(0.0, 255.0) as u8;
                        dst[1] = (sg * sa + dg * (1.0 - sa)).clamp(0.0, 255.0) as u8;
                        dst[2] = (sb * sa + db * (1.0 - sa)).clamp(0.0, 255.0) as u8;
                    }
                    dst[3] = 255;
                }
            }
        }
    }

    match canvas.save(out_path) {
        Ok(()) => println!("written {out_path}"),
        Err(e) => eprintln!("save failed: {e}"),
    }
}
