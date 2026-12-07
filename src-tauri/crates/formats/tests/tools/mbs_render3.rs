//! Scene compositing (v3): OSB layer transforms, s0 fog, loop wrap-around.
//!
//! Chain:
//!   OSB lane(scrollX/scrollY/loopX) -> child particle(Pos/Scale/RotZ/ReverseX/Y)
//!     -> mbs s9(layer) -> sa[](bones) -> s8[](timeline) -> s7(transform) + s6(content)
//!     -> s4[] -> s0(fog corners) / s1(UV) / s2(world xy) / tex(texture page)
//!
//! Differences from v2 (per the Ghidra decompilation of FUN_71002931e0 and the measured OSB fields):
//!   1. s2 coordinates are layer-local space (every layer bbox is centred on the origin), so they
//!      only reach the world through the particle Pos/Scale; v2 missed that and got position and order wrong.
//!   2. Draw order is the OSB node tree order, not the BG index order.
//!   3. The s0 fog colour is applied as per-vertex RGBA modulation (bilinear over four corners).
//!   4. loopX wrap: tile by the layer content width and take the modulo, so an endless pan never runs off.
//!
//! Usage:
//!   mbs_render3 <in.mbs> <tex.ftx> <place.txt> <out.png> [t:ms] [cam:px]

use std::path::Path;

use image::{ImageBuffer, Rgba};

use formats::mbs::v55::FogQuad;

struct Quad {
    /// Draw order (line number in place.txt, i.e. the OSB tree order)
    order: usize,
    tex: usize,
    uv: [[f32; 2]; 4],
    xy: [[f32; 2]; 4],
    /// Per-vertex RGBA fog (0..1), all ones by default
    fog: [[f32; 4]; 4],
    /// RGBA tint from s7.fog (tint + alpha in the reference implementation)
    tint: [f32; 4],
    /// s4.bits & 0x04: no texture, fill with the fog colour (s4_flags('tex') in quad.rs)
    solid: bool,
    /// Additive only when s4.blend == 1 and explicitly enabled
    additive: bool,
}

/// One place.txt line: where one mbs layer sits in the world.
struct Place {
    name: String,
    pos: [f32; 2],
    scale: [f32; 2],
    rot_z: f32,
    rev_x: bool,
    rev_y: bool,
    scroll: [f32; 2],
    loop_x: f32,
}

fn parse_color(s: &str) -> [f32; 4] {
    let h = s.trim_start_matches('#');
    if h.len() < 6 {
        return [1.0; 4];
    }
    let get = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(255) as f32 / 255.0;
    let a = if h.len() >= 8 { get(6) } else { 1.0 };
    [get(0), get(2), get(4), a]
}

fn fog_verts(f: Option<&FogQuad>) -> [[f32; 4]; 4] {
    // For A/B tests: NO_FOG=1 turns the s0 fog off
    if std::env::var("NO_FOG").is_ok() {
        return [[1.0; 4]; 4];
    }
    match f {
        Some(FogQuad::One(c)) => {
            let v = parse_color(c);
            [v; 4]
        }
        Some(FogQuad::Four(c)) => [
            parse_color(&c[0]),
            parse_color(&c[1]),
            parse_color(&c[2]),
            parse_color(&c[3]),
        ],
        None => [[1.0; 4]; 4],
    }
}

fn flags_of(bits: &str) -> u64 {
    u64::from_str_radix(bits.trim_start_matches("0x"), 16).unwrap_or(0)
}

/// Fold an offset back into [-p/2, p/2), the wrap period of loopX.
///
/// loopX is the modulus after which a scroll wraps (the LoopX field of an OSB lane,
/// measured as 1280 = viewport width). Taking the offset modulo keeps an endless pan
/// on screen, instead of duplicating a single-instance sun glow the way "tile copy" would.
fn wrap_period(v: f32, p: f32) -> f32 {
    if p <= 1.0 {
        return v;
    }
    let mut r = v % p;
    if r > p * 0.5 {
        r -= p;
    } else if r < -p * 0.5 {
        r += p;
    }
    r
}

/// Catmull-Rom weights in prev / cur / next / next2 order (f_700058c1c8, sceneDraw.splineWeights).
fn spline_weights(t: f32) -> [f32; 4] {
    let c0 = t * t;
    let c1 = c0 * t;
    [
        -0.5 * c1 + c0 - 0.5 * t,
        1.5 * c1 - 2.5 * c0 + 1.0,
        -1.5 * c1 + 2.0 * c0 + 0.5 * t,
        0.5 * c1 - 0.5 * c0,
    ]
}

/// The three mix modes of f_700058c0a0: 0 hold, 1 linear, 2 Catmull-Rom.
fn mix_val(p: f32, a: f32, b: f32, c: f32, t: f32, w: [f32; 4], mix_id: i64) -> f32 {
    match mix_id {
        1 => a + (b - a) * t,
        2 => p * w[0] + a * w[1] + b * w[2] + c * w[3],
        _ => a,
    }
}

struct Tex {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

/// Expand one bone timeline with the loop/last bits of s8 (same as sas8_loop in quad.rs).
fn timeline(doc: &formats::mbs::V55, base: i64) -> Vec<usize> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashMap::new();
    let mut step: i64 = 0;
    loop {
        let key = base + step;
        if key < 0 {
            break;
        }
        let Some(s8) = doc.s8.get(key as usize) else {
            break;
        };
        // Loop detection: stop when a node repeats (quad.rs records loop_id when the line table hits and breaks)
        if seen.contains_key(&(key as usize)) {
            break;
        }
        seen.insert(key as usize, out.len());
        out.push(key as usize);
        let flags = flags_of(&s8.bits);
        if flags & 0x04 != 0 {
            step = s8.loop_;
        } else if flags & 0x800 != 0 {
            break;
        } else {
            step += 1;
        }
        if out.len() > 8192 {
            break;
        }
    }
    out
}

/// Walk the timeline by accumulating s8.time and return (start, end, blend factor).
fn sample_at(doc: &formats::mbs::V55, seq: &[usize], t: f64) -> (usize, usize, f32) {
    let durs: Vec<f64> = seq.iter().map(|&k| doc.s8[k].time.max(1) as f64).collect();
    let total: f64 = durs.iter().sum();
    if total <= 0.0 {
        return (0, 0, 0.0);
    }
    let tt = t.rem_euclid(total);
    let mut acc = 0.0;
    for (k, &d) in durs.iter().enumerate() {
        if tt < acc + d {
            let mut u = (tt - acc) / d;
            // f_700058e80c: when in_rate > 1 the elapsed time is quantised to 1/rate steps (stepped animation);
            // rate <= 1 is a continuous ramp. Equivalent to t = floor(f*N)/N with N = duration/rate.
            let rate = doc.s8[seq[k]].rate;
            if rate > 1 {
                let n = (d / rate as f64).max(1.0);
                u = (u * n).floor() / n;
            }
            return (k, (k + 1).min(seq.len() - 1), u as f32);
        }
        acc += d;
    }
    (seq.len() - 1, seq.len() - 1, 0.0)
}

fn load_places(path: &str) -> Vec<Place> {
    let mut out = Vec::new();
    for line in std::fs::read_to_string(path).unwrap_or_default().lines() {
        let f: Vec<&str> = line.split('|').collect();
        // name|px|py|pz|sx|sy|rotz|color|revx|revy|initTime|anime|scrollX|scrollY|loopX
        if f.len() < 15 {
            continue;
        }
        let g = |i: usize| f[i].trim().parse::<f32>().unwrap_or(0.0);
        out.push(Place {
            name: f[0].trim().to_string(),
            pos: [g(1), g(2)],
            scale: [g(4), g(5)],
            rot_z: g(6),
            rev_x: f[8].trim() == "1",
            rev_y: f[9].trim() == "1",
            scroll: [g(12), g(13)],
            loop_x: g(14),
        });
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 4 {
        eprintln!("usage: mbs_render3 <in.mbs> <tex.ftx> <place.txt> <out.png> [t:ms] [cam:px]");
        std::process::exit(2);
    }
    let (mbs_path, ftx_path, place_path, out_path) = (&args[0], &args[1], &args[2], &args[3]);

    let mut time: f64 = 0.0;
    let mut cam: f32 = 0.0;
    // The vertical camera offset is separate: scrollY may only scale the camera Y offset, never reuse X
    let mut camy: f32 = 0.0;
    // No automatic tiling by default: the OSB already places several instances explicitly (e.g. BG_06 twice),
    // and copying again would turn a single-instance sun glow into two.
    let mut tile = false;
    let mut only: Option<String> = None;
    // Reference implementation pixiScene.ts: this title's blend table only holds normal, so ids 1..3
    // are treated as normal as well; additive is off by default and must be passed explicitly to compare.
    let mut use_additive = false;
    // The Scale of an OSB particle node is not applied by default: s2 already carries the design size
    // (BG_00 2037x684 ~ 1280x720 plus horizontal slack), and multiplying by 0.66/0.76 leaves the ground short of the bottom edge (see the SCENE_COMPOSE_V3 coverage test).
    let mut use_scale = false;
    for a in args.iter().skip(4) {
        if let Some(v) = a.strip_prefix("t:") {
            time = v.parse().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("camy:") {
            camy = v.parse().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("cam:") {
            cam = v.parse().unwrap_or(0.0);
        } else if a == "tile" {
            tile = true;
        } else if a == "additive" {
            use_additive = true;
        } else if a == "scale" {
            use_scale = true;
        } else if let Some(v) = a.strip_prefix("only:") {
            only = Some(v.to_string());
        }
    }

    let doc = match formats::mbs::parse_file(Path::new(mbs_path), "swi_sent") {
        Ok(v) => v,
        Err(e) => {
            eprintln!("mbs parse failed: {e}");
            std::process::exit(1);
        }
    };
    let pages = match formats::ftx::decode_file(Path::new(ftx_path)) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("ftx decode failed: {e}");
            std::process::exit(1);
        }
    };
    let texs: Vec<Tex> = pages
        .iter()
        .map(|p| Tex {
            w: p.width,
            h: p.height,
            px: p.rgba(),
        })
        .collect();
    for (i, t) in texs.iter().enumerate() {
        println!("tex[{i}] {}x{}", t.w, t.h);
    }

    let places = load_places(place_path);
    if places.is_empty() {
        eprintln!("place file is empty or malformed (needs name|px|py|pz|sx|sy|rotz|color|revx|revy|...|scrollX|scrollY|loopX)");
        std::process::exit(1);
    }
    println!("{} place entries (drawn in OSB tree order)", places.len());

    let mut quads: Vec<Quad> = Vec::new();
    let mut report: Vec<(String, usize, usize, f32, f32)> = Vec::new();
    // "Content width" of each place, used as the tiling period of the loop wrap
    let mut periods: Vec<f32> = vec![0.0; places.len()];
    // Vertical union of all content without the parallax offset, used to aim the viewport at the content
    let mut frame_lo = f32::MAX;
    let mut frame_hi = f32::MIN;

    for (pi, pl) in places.iter().enumerate() {
        if let Some(o) = &only {
            if &pl.name != o {
                continue;
            }
        }
        // Find s9 by name; the first wins when the name repeats (an OSB layer with several instances shares one s9)
        let Some(s9k) = doc.s9.iter().position(|s| s.name == pl.name) else {
            println!("  !! layer not found: {}", pl.name);
            continue;
        };
        let s9 = &doc.s9[s9k];
        let sa_base = s9.sa.first().copied().unwrap_or(0);
        let sa_count = s9.sa.get(1).copied().unwrap_or(0);

        // The RotZ of an OSB particle node is stored in degrees (measured -27 / -18 / 9 style integers;
        // the engine multiplies those by 0.017453292 on use, see FUN_7100293fd0 / FUN_710028e0c0)
        let rot_rad = pl.rot_z.to_radians();
        let (cos, sin) = (rot_rad.cos(), rot_rad.sin());
        let bx = if pl.rev_x { -1.0 } else { 1.0 };
        let by = if pl.rev_y { -1.0 } else { 1.0 };
        // Camera offset -> world offset of this layer (scrollX is the parallax factor)
        // Horizontal wraps on loopX so an endless pan always stays inside +-loopX/2;
        // vertical has no period (OSB LoopY is 100000, i.e. no wrap),
        // and a mirror flip only affects geometry, never the parallax direction.
        let shift = [
            wrap_period(-cam * pl.scroll[0], pl.loop_x),
            -camy * pl.scroll[1],
        ];

        let before = quads.len();
        let mut minx = f32::MAX;
        let mut maxx = f32::MIN;

        for i in 0..sa_count.max(0) {
            let Some(sa) = doc.sa.get((sa_base + i) as usize) else {
                continue;
            };
            let base = sa.s8.first().copied().unwrap_or(0);
            let seq = timeline(&doc, base);
            if seq.is_empty() {
                continue;
            }
            let (ia, ib, u) = sample_at(&doc, &seq, time);
            let s8 = &doc.s8[seq[ia]];
            let flags = flags_of(&s8.bits);
            // The mix mode comes from s8.in_s7 (quad.rs: matrix_mix_id = s8.in_s7),
            // with the semantics of f_700058c0a0 / sceneDraw.mixS7:
            //   0 = hold current frame  1 = linear  2 = Catmull-Rom (needs prev / next / next2)
            let mix_id = s8.in_s7;
            let prev_i = if ia > 0 { seq[ia - 1] } else { seq[ia] };
            let next2_i = if ib + 1 < seq.len() {
                seq[ib + 1]
            } else {
                seq[ib]
            };
            let s7_of = |k: usize| doc.s8.get(k).and_then(|b| doc.s7.get(b.s7 as usize));
            let (Some(s7p), Some(s7a), Some(s7b), Some(s7c)) = (
                s7_of(prev_i),
                s7_of(seq[ia]),
                s7_of(seq[ib]),
                s7_of(next2_i),
            ) else {
                continue;
            };
            let w = spline_weights(u);
            let pick4 =
                |p: &Vec<f32>, a: &Vec<f32>, b: &Vec<f32>, c: &Vec<f32>, i: usize, d: f32| {
                    mix_val(
                        *p.get(i).unwrap_or(&d),
                        *a.get(i).unwrap_or(&d),
                        *b.get(i).unwrap_or(&d),
                        *c.get(i).unwrap_or(&d),
                        u,
                        w,
                        mix_id,
                    )
                };
            let mv: Vec<f32> = (0..3)
                .map(|i| pick4(&s7p.move_, &s7a.move_, &s7b.move_, &s7c.move_, i, 0.0))
                .collect();
            let rt: Vec<f32> = (0..3)
                .map(|i| pick4(&s7p.rotate, &s7a.rotate, &s7b.rotate, &s7c.rotate, i, 0.0))
                .collect();
            let sc: Vec<f32> = (0..2)
                .map(|i| pick4(&s7p.scale, &s7a.scale, &s7b.scale, &s7c.scale, i, 1.0))
                .collect();
            // A literal translation of f_700058d188 + f_700058e014: row vectors, p' = p*M,
            // write the scale, then right-multiply Rz -> Rx -> Ry, put the translation in m[12..14], negate a flip by whole column.
            // Sample with x' = m0*x + m4*y + m12 and y' = m1*x + m5*y + m13 (f_700057e970).
            let m = formats::mbs::matrix::engine_matrix(
                &mv,
                &rt,
                &sc,
                flags & 0x01 != 0,
                flags & 0x02 != 0,
            );
            let (m0, m1, m4, m5, m12, m13) = (m[0], m[1], m[4], m[5], m[12], m[13]);

            // s7.fog = #RRGGBBAA is a whole-frame tint + alpha (parseColor -> tint/alpha in the reference implementation).
            // Colour and matrix share one mix_id and blend factor (sceneDraw.mixColor and mixS7 share a source).
            let cp = parse_color(&s7p.fog);
            let ca = parse_color(&s7a.fog);
            let cb = parse_color(&s7b.fog);
            let cc = parse_color(&s7c.fog);
            let tint = [
                mix_val(cp[0], ca[0], cb[0], cc[0], u, w, mix_id),
                mix_val(cp[1], ca[1], cb[1], cc[1], u, w, mix_id),
                mix_val(cp[2], ca[2], cb[2], cc[2], u, w, mix_id),
                mix_val(cp[3], ca[3], cb[3], cc[3], u, w, mix_id),
            ];

            let Some(s6) = doc.s6.get(s8.s6 as usize) else {
                continue;
            };
            let s4_base = s6.s4.first().copied().unwrap_or(0);
            let s4_count = s6.s4.get(1).copied().unwrap_or(0);

            for k in 0..s4_count.max(0) {
                let Some(s4) = doc.s4.get((s4_base + k) as usize) else {
                    continue;
                };
                if flags_of(&s4.bits) & 0x02 != 0 {
                    continue; // skip bit
                }
                let s0k = s4.s0s1s2.first().copied().unwrap_or(-1);
                let s1k = s4.s0s1s2.get(1).copied().unwrap_or(-1);
                let s2k = s4.s0s1s2.get(2).copied().unwrap_or(-1);
                // s4.bits & 0x04 = no texture: fill the whole block with the fog colour (quad.rs: s4_flags('tex'))
                let solid = flags_of(&s4.bits) & 0x04 != 0;
                let Some(xy_src) = (s2k >= 0).then(|| doc.s2.get(s2k as usize)).flatten() else {
                    continue;
                };
                let uv_src: &[f32] = if solid {
                    &[]
                } else {
                    match (s1k >= 0).then(|| doc.s1.get(s1k as usize)).flatten() {
                        Some(v) => v.as_slice(),
                        None => continue,
                    }
                };
                if xy_src.len() < 8 || (!solid && uv_src.len() < 8) {
                    continue;
                }
                let tex = s4.tex.max(0) as usize;
                if !solid && tex >= texs.len() {
                    continue;
                }
                // s1 is either a normalised UV or a pixel coordinate (the sceneDraw.srcUvs rule:
                // any component > 1 means pixels, divided by the texture width/height).
                let (uv_div_w, uv_div_h) = if !solid && uv_src.iter().take(8).any(|v| *v > 1.0) {
                    let t = &texs[tex];
                    (t.w as f32, t.h as f32)
                } else {
                    (1.0f32, 1.0f32)
                };
                let fog = fog_verts((s0k >= 0).then(|| doc.s0.get(s0k as usize)).flatten());
                let mut uv = [[0.0f32; 2]; 4];
                let mut xy = [[0.0f32; 2]; 4];
                for v in 0..4 {
                    if !solid {
                        uv[v] = [uv_src[v * 2] / uv_div_w, uv_src[v * 2 + 1] / uv_div_h];
                    }
                    // 1) s7 transform (layer-local animation), row vectors: x' = m0*x + m4*y + m12
                    let x = m0 * xy_src[v * 2] as f64 + m4 * xy_src[v * 2 + 1] as f64 + m12;
                    let y = m1 * xy_src[v * 2] as f64 + m5 * xy_src[v * 2 + 1] as f64 + m13;
                    // 2) layer scale + flip (scale off by default)
                    let sx = if use_scale { pl.scale[0] } else { 1.0 };
                    let sy = if use_scale { pl.scale[1] } else { 1.0 };
                    let lx = x as f32 * sx * bx;
                    let ly = y as f32 * sy * by;
                    // 3) layer rotation (about the origin)
                    let rx = lx * cos - ly * sin;
                    let ry = lx * sin + ly * cos;
                    // 4) layer translation + camera parallax offset
                    let wx = pl.pos[0] + rx;
                    let wy = pl.pos[1] + ry;
                    xy[v] = [wx + shift[0], wy + shift[1]];
                    minx = minx.min(xy[v][0]);
                    maxx = maxx.max(xy[v][0]);
                    // Vertical union for framing: no parallax offset, otherwise centring cancels the parallax
                    frame_lo = frame_lo.min(wy);
                    frame_hi = frame_hi.max(wy);
                }
                quads.push(Quad {
                    order: pi,
                    tex,
                    uv,
                    xy,
                    fog,
                    tint,
                    solid,
                    additive: s4.blend == 1 && use_additive,
                });
            }
        }
        let w = if minx.is_finite() { maxx - minx } else { 0.0 };
        periods[pi] = w;
        println!(
            "  [{pi}] {:8} pos=({:.1},{:.1}) scale=({:.2},{:.2}) revX={} scrollX={:.2} loopX={:.0} -> offset=({:.1},{:.1})",
            pl.name, pl.pos[0], pl.pos[1], pl.scale[0], pl.scale[1],
            pl.rev_x as u8, pl.scroll[0], pl.loop_x, shift[0], shift[1]
        );
        report.push((
            pl.name.clone(),
            sa_count.max(0) as usize,
            quads.len() - before,
            w,
            pl.scroll[0],
        ));
    }

    println!("\nDraw list (OSB tree order):");
    for (n, sa, q, w, s) in &report {
        println!("  {n:8} bones={sa:2} quads={q:4} contentWidth={w:7.0} scrollX={s:.2}");
    }
    println!("Total quads: {}", quads.len());

    // ---- Rasterise ----
    // 1280x720 viewport, world origin at the centre, y down (measured to match the mbs world)
    let vw = 1280.0f64;
    let vh = 720.0f64;
    let (wx0, wx1) = (-vw * 0.5, vw * 0.5);
    // Centre vertically on the content union: each layer union is about 707 tall, right for a 720 frame,
    // while pinning the viewport to +-360 leaves a black bar at the bottom. No horizontal centring (it would eat the parallax).
    let cy = if frame_lo.is_finite() && frame_hi > frame_lo {
        ((frame_lo + frame_hi) * 0.5) as f64
    } else {
        0.0
    };
    let (wy0, wy1) = (cy - vh * 0.5, cy + vh * 0.5);
    println!("viewport y = [{wy0:.1}, {wy1:.1}] (content union [{frame_lo:.1}, {frame_hi:.1}])");
    let out_w = 1280u32;
    let out_h = 720u32;

    // Debug: paint unpainted areas magenta, to tell "never drawn" from "the art is black"
    let bg = if std::env::var("DEBUG_COVER").is_ok() {
        Rgba([255, 0, 255, 255])
    } else {
        Rgba([0, 0, 0, 255])
    };
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_pixel(out_w, out_h, bg);

    let mut drawn = 0usize;
    let mut culled = 0usize;

    // Draw in OSB tree order (v2 used BG index order and got the layering wrong)
    let mut sorted: Vec<&Quad> = quads.iter().collect();
    sorted.sort_by_key(|q| q.order);

    for q in sorted {
        // Flat blocks need no texture page
        let fallback;
        let tex = match texs.get(q.tex) {
            Some(t) => t,
            None if q.solid => {
                fallback = Tex {
                    w: 1,
                    h: 1,
                    px: vec![0, 0, 0, 0],
                };
                &fallback
            }
            None => continue,
        };
        // loop wrap: tile by the content width of this layer until the viewport is covered
        let (qminx, qmaxx) = {
            let mut a = f32::MAX;
            let mut b = f32::MIN;
            for v in 0..4 {
                a = a.min(q.xy[v][0]);
                b = b.max(q.xy[v][0]);
            }
            (a, b)
        };
        let period = periods.get(q.order).copied().unwrap_or(0.0) as f64;
        let tiles: Vec<f64> = if tile && period > 1.0 && period < vw {
            // Only tile when the content is narrower than the viewport, otherwise copies would stack
            let mut v = Vec::new();
            let kmin = ((wx0 - qmaxx as f64) / period).floor() as i32;
            let kmax = ((wx1 - qminx as f64) / period).ceil() as i32;
            for k in kmin..=kmax {
                v.push(k as f64 * period);
            }
            v
        } else {
            vec![0.0]
        };

        for off in tiles {
            for tri in [[0usize, 1, 2], [0, 2, 3]] {
                let (a, b, c) = (tri[0], tri[1], tri[2]);
                let pa = [q.xy[a][0] as f64 + off, q.xy[a][1] as f64];
                let pb = [q.xy[b][0] as f64 + off, q.xy[b][1] as f64];
                let pc = [q.xy[c][0] as f64 + off, q.xy[c][1] as f64];
                // World bbox -> output pixel bbox; walk pixels and invert to world coordinates so
                // adjacent quads cannot each drop half a row and leave horizontal seams.
                let pminx =
                    (((pa[0].min(pb[0]).min(pc[0]) - wx0) / vw) * out_w as f64).floor() as i64;
                let pmaxx =
                    (((pa[0].max(pb[0]).max(pc[0]) - wx0) / vw) * out_w as f64).ceil() as i64;
                let pminy =
                    (((pa[1].min(pb[1]).min(pc[1]) - wy0) / vh) * out_h as f64).floor() as i64;
                let pmaxy =
                    (((pa[1].max(pb[1]).max(pc[1]) - wy0) / vh) * out_h as f64).ceil() as i64;
                let minx = pminx.max(0);
                let maxx = pmaxx.min(out_w as i64 - 1);
                let miny = pminy.max(0);
                let maxy = pmaxy.min(out_h as i64 - 1);
                if minx > maxx || miny > maxy {
                    continue;
                }
                let area = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pc[0] - pa[0]) * (pb[1] - pa[1]);
                if area.abs() < 1e-12 {
                    continue;
                }
                for iy in miny..=maxy {
                    for ix in minx..=maxx {
                        let fx = wx0 + (ix as f64 + 0.5) / out_w as f64 * vw;
                        let fy = wy0 + (iy as f64 + 0.5) / out_h as f64 * vh;
                        let w0 = ((pb[0] - fx) * (pc[1] - fy) - (pc[0] - fx) * (pb[1] - fy)) / area;
                        let w1 = ((pc[0] - fx) * (pa[1] - fy) - (pa[0] - fx) * (pc[1] - fy)) / area;
                        let w2 = 1.0 - w0 - w1;
                        let (px, py) = (ix as i32, iy as i32);
                        if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 {
                            continue;
                        }
                        let u = (w0 * q.uv[a][0] as f64
                            + w1 * q.uv[b][0] as f64
                            + w2 * q.uv[c][0] as f64) as f32;
                        let v = (w0 * q.uv[a][1] as f64
                            + w1 * q.uv[b][1] as f64
                            + w2 * q.uv[c][1] as f64) as f32;
                        if !q.solid && (!(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v)) {
                            continue;
                        }
                        // s0 fog: per-vertex RGBA, interpolated with the same barycentric weights
                        let mut fog = [0.0f32; 4];
                        for ch in 0..4 {
                            fog[ch] = (w0 * q.fog[a][ch] as f64
                                + w1 * q.fog[b][ch] as f64
                                + w2 * q.fog[c][ch] as f64)
                                as f32;
                        }
                        let sa = q.fog[a][3] * (w0 as f32)
                            + q.fog[b][3] * (w1 as f32)
                            + q.fog[c][3] * (w2 as f32);
                        if sa * q.tint[3] <= 0.002 {
                            culled += 1;
                            continue;
                        }
                        let (sr, sg, sb, alpha) = if q.solid {
                            // No texture: use fog * tint as the fill colour
                            (
                                fog[0] * q.tint[0] * 255.0,
                                fog[1] * q.tint[1] * 255.0,
                                fog[2] * q.tint[2] * 255.0,
                                fog[3] * q.tint[3],
                            )
                        } else {
                            let tx = ((u * tex.w as f32) as u32).min(tex.w - 1);
                            let ty = ((v * tex.h as f32) as u32).min(tex.h - 1);
                            let o = ((ty * tex.w + tx) * 4) as usize;
                            (
                                tex.px[o] as f32 * fog[0] * q.tint[0],
                                tex.px[o + 1] as f32 * fog[1] * q.tint[1],
                                tex.px[o + 2] as f32 * fog[2] * q.tint[2],
                                // Alpha: texture alpha * vertex fog alpha * s7.fog alpha
                                tex.px[o + 3] as f32 / 255.0 * fog[3] * q.tint[3],
                            )
                        };
                        if alpha <= 0.002 {
                            culled += 1;
                            continue;
                        }
                        let (dx, dy) = (px, py);
                        let dst = canvas.get_pixel_mut(dx as u32, dy as u32);
                        let (dr, dg, db) = (dst[0] as f32, dst[1] as f32, dst[2] as f32);
                        if q.additive {
                            dst[0] = (dr + sr * alpha).clamp(0.0, 255.0) as u8;
                            dst[1] = (dg + sg * alpha).clamp(0.0, 255.0) as u8;
                            dst[2] = (db + sb * alpha).clamp(0.0, 255.0) as u8;
                        } else {
                            dst[0] = (sr * alpha + dr * (1.0 - alpha)).clamp(0.0, 255.0) as u8;
                            dst[1] = (sg * alpha + dg * (1.0 - alpha)).clamp(0.0, 255.0) as u8;
                            dst[2] = (sb * alpha + db * (1.0 - alpha)).clamp(0.0, 255.0) as u8;
                        }
                        dst[3] = 255;
                        drawn += 1;
                    }
                }
            }
        }
    }

    println!("wrote {drawn} pixels, culled {culled} by fog");
    match canvas.save(out_path) {
        Ok(()) => println!("written {out_path}"),
        Err(e) => eprintln!("save failed: {e}"),
    }
}
