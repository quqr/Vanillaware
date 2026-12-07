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

mod paint;
mod sample;

use paint::paint;
use sample::*;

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
    paint(&texs, &quads, &periods, tile, frame_lo, frame_hi, out_path);
}
