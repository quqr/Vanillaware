//! Whole-scene compositing: one OSB may use several mbs files (dote00_mone00 for the empty backdrop,
//! hikoki for the bombing), and this tool resolves each particle node's "mbs + layer name + placement" from a place file, then composites one 1280x720 image.
//!
//! One place file line (line order = draw order = OSB node tree order):
//!   name|px|py|pz|sx|sy|rotz|color|revx|revy|initTime|anime|scrollX|scrollY|loopX|mbs
//! The 16th column (mbs file name) is optional; when absent every row uses the single file given by --mbs.
//!
//! Usage:
//!   scene_render <place.txt> <resdir> <out.png> [t:ms] [cam:px] [camy:px] [only:layer] [tile]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use image::{ImageBuffer, Rgba};

use formats::mbs::v55::FogQuad;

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

struct Source {
    name: String,
    doc: formats::mbs::V55,
    texs: Vec<Tex>,
}

struct Quad {
    order: usize,
    src: usize,
    tex: usize,
    uv: [[f32; 2]; 4],
    xy: [[f32; 2]; 4],
    fog: [[f32; 4]; 4],
    /// The Color field of a particle node (#rrggbbaa), multiplied with the s0 fog
    tint: [f32; 4],
    /// s4.bits & 0x04: no texture, fill with the fog colour (s4_flags('tex') in quad.rs)
    solid: bool,
    additive: bool,
}

struct Place {
    name: String,
    mbs: Option<String>,
    pos: [f32; 2],
    scale: [f32; 2],
    rot_z: f32,
    rev_x: bool,
    rev_y: bool,
    scroll: [f32; 2],
    loop_x: f32,
    color: [f32; 4],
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

fn timeline(doc: &formats::mbs::V55, base: i64) -> Vec<usize> {
    let mut out = Vec::new();
    let mut seen: HashMap<usize, usize> = HashMap::new();
    let mut step: i64 = 0;
    loop {
        let key = base + step;
        if key < 0 {
            break;
        }
        let Some(s8) = doc.s8.get(key as usize) else {
            break;
        };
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

fn load_places(path: &str, default_mbs: Option<&str>) -> Vec<Place> {
    let mut out = Vec::new();
    for line in std::fs::read_to_string(path).unwrap_or_default().lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('|').collect();
        if f.len() < 15 {
            continue;
        }
        let g = |i: usize| f[i].trim().parse::<f32>().unwrap_or(0.0);
        let mbs = f
            .get(15)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| default_mbs.map(|s| s.to_string()));
        out.push(Place {
            name: f[0].trim().to_string(),
            mbs,
            pos: [g(1), g(2)],
            scale: [g(4), g(5)],
            rot_z: g(6),
            rev_x: f[8].trim() == "1",
            rev_y: f[9].trim() == "1",
            color: parse_color(f[7]),
            scroll: [g(12), g(13)],
            loop_x: g(14),
        });
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 {
        eprintln!("usage: scene_render <place.txt> <resdir> <out.png> [t:ms] [cam:px] [camy:px] [only:layer] [tile] [--mbs name]");
        std::process::exit(2);
    }
    let (place_path, res_dir, out_path) = (&args[0], PathBuf::from(&args[1]), &args[2]);

    let mut time: f64 = 0.0;
    let mut cam: f32 = 0.0;
    let mut camy: f32 = 0.0;
    let mut tile = false;
    // The particle Scale is ignored by default: applying it leaves the ground layer short of the bottom edge
    // (black bar), and a 1280x720 frame must not have gaps, so only Pos is applied.
    let mut use_scale = false;
    // When names do not match, bind by "order of first appearance of distinct names" to s9 (counts must be equal)
    let mut bind_order = true;
    let mut only: Option<String> = None;
    let mut default_mbs: Option<String> = None;
    // The s4.blend material table is not in the container (pixiScene.ts: KNOWN_BLENDS only has {0: normal},
    // unknown ids fall back to normal, deliberately no invented additive/multiply).
    // So normal is the default; additive is only an explicit A/B switch, same name and meaning as in mbs_render3.
    let mut use_additive = false;
    let mut i = 3;
    while i < args.len() {
        let a = &args[i];
        if let Some(v) = a.strip_prefix("t:") {
            time = v.parse().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("camy:") {
            camy = v.parse().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("cam:") {
            cam = v.parse().unwrap_or(0.0);
        } else if a == "tile" {
            tile = true;
        } else if a == "scale" {
            use_scale = true;
        } else if a == "nobind" {
            bind_order = false;
        } else if a == "additive" {
            use_additive = true;
        } else if let Some(v) = a.strip_prefix("only:") {
            only = Some(v.to_string());
        } else if a == "--mbs" {
            i += 1;
            default_mbs = args.get(i).cloned();
        }
        i += 1;
    }

    let places = load_places(place_path, default_mbs.as_deref());
    if places.is_empty() {
        eprintln!("place file is empty or malformed");
        std::process::exit(1);
    }

    // ---- Load mbs and textures on demand ----
    let mut sources: Vec<Source> = Vec::new();
    let mut src_index: HashMap<String, usize> = HashMap::new();
    let mut missing: Vec<String> = Vec::new();

    for pl in &places {
        let Some(mbs) = &pl.mbs else { continue };
        if src_index.contains_key(mbs) {
            continue;
        }
        let mbs_path = res_dir.join(format!("{mbs}.mbs"));
        if !mbs_path.is_file() {
            if !missing.contains(mbs) {
                missing.push(mbs.clone());
            }
            continue;
        }
        let doc = match formats::mbs::parse_file(Path::new(&mbs_path), "swi_sent") {
            Ok(d) => d,
            Err(e) => {
                println!("  !! parse failed {mbs}: {e}");
                missing.push(mbs.clone());
                continue;
            }
        };
        let mut texs = Vec::new();
        let ftx_path = res_dir.join(format!("{mbs}.ftx"));
        if ftx_path.is_file() {
            match formats::ftx::decode_file(Path::new(&ftx_path)) {
                Ok(pages) => {
                    for p in &pages {
                        texs.push(Tex {
                            w: p.width,
                            h: p.height,
                            px: p.rgba(),
                        });
                    }
                }
                Err(e) => println!("  !! texture decode failed {mbs}.ftx: {e}"),
            }
        }
        println!(
            "loaded {mbs:26} layers={:2} pages={}",
            doc.s9.len(),
            texs.len()
        );
        src_index.insert(mbs.clone(), sources.len());
        sources.push(Source {
            name: mbs.clone(),
            doc,
            texs,
        });
    }
    if !missing.is_empty() {
        println!("missing resources (skipped): {missing:?}");
    }
    if sources.is_empty() {
        eprintln!("no usable mbs");
        std::process::exit(1);
    }

    // ---- Layer binding ----
    // Normal case: the caption prefix of the OSB particle is the s9.name of the mbs (e.g. BG_00 in hasinoue00).
    // Some mbs files have their s9 names replaced by a00/a01/..., so the names do not match, but the number of
    // distinct names equals the s9 count (dote00_mone00: 47 distinct names vs 47 s9), so map them in first-appearance order.
    let mut rank: HashMap<(String, String), usize> = HashMap::new();
    let mut distinct: HashMap<String, usize> = HashMap::new();
    {
        let mut seen: HashMap<String, Vec<String>> = HashMap::new();
        for pl in &places {
            let Some(m) = &pl.mbs else { continue };
            let list = seen.entry(m.clone()).or_default();
            if !list.contains(&pl.name) {
                rank.insert((m.clone(), pl.name.clone()), list.len());
                list.push(pl.name.clone());
            }
        }
        for (m, v) in seen {
            distinct.insert(m, v.len());
        }
    }
    // Bind by order only when "distinct name count == s9 count", to avoid guessing
    let order_ok: HashMap<String, bool> = sources
        .iter()
        .map(|s| {
            let d = distinct.get(&s.name).copied().unwrap_or(0);
            (s.name.clone(), d == s.doc.s9.len())
        })
        .collect();
    for (m, ok) in &order_ok {
        if !*ok {
            println!(
                "  note: {m} has ({}) distinct names != s9 count, not binding when names do not match",
                distinct.get(m).copied().unwrap_or(0)
            );
        }
    }

    // ---- Collect primitives ----
    let mut quads: Vec<Quad> = Vec::new();
    let mut frame_lo = f32::MAX;
    let mut frame_hi = f32::MIN;
    let mut periods: Vec<f32> = vec![0.0; places.len()];
    let mut by_name = 0usize;
    let mut by_order = 0usize;
    let mut skipped_layer = 0usize;

    for (pi, pl) in places.iter().enumerate() {
        if let Some(o) = &only {
            if &pl.name != o {
                continue;
            }
        }
        let Some(mbs) = &pl.mbs else { continue };
        let Some(&si) = src_index.get(mbs) else {
            continue;
        };
        let doc = &sources[si].doc;
        let found = doc.s9.iter().position(|s| s.name == pl.name);
        let (s9k, how) = match found {
            Some(k) => (k, 0u8),
            None => {
                // Fallback: map by order of first appearance; do not guess when the counts differ
                let r = rank.get(&(mbs.clone(), pl.name.clone())).copied();
                let allow = order_ok.get(mbs).copied().unwrap_or(false);
                match r {
                    Some(r) if allow && r < doc.s9.len() && bind_order => (r, 1u8),
                    _ => {
                        skipped_layer += 1;
                        continue;
                    }
                }
            }
        };
        match how {
            0 => by_name += 1,
            _ => by_order += 1,
        }
        let s9 = &doc.s9[s9k];
        let sa_base = s9.sa.first().copied().unwrap_or(0);
        let sa_count = s9.sa.get(1).copied().unwrap_or(0);

        // The RotZ of an OSB particle node is stored in degrees (measured -27 / -18 / 9 style integers;
        // the engine multiplies those by 0.017453292 on use, see FUN_7100293fd0 / FUN_710028e0c0)
        let rot_rad = pl.rot_z.to_radians();
        let (cos, sin) = (rot_rad.cos(), rot_rad.sin());
        let bx = if pl.rev_x { -1.0 } else { 1.0 };
        let by = if pl.rev_y { -1.0 } else { 1.0 };
        let shift = [
            wrap_period(-cam * pl.scroll[0], pl.loop_x),
            -camy * pl.scroll[1],
        ];

        let before = quads.len();
        let mut minx = f32::MAX;
        let mut maxx = f32::MIN;

        for b in 0..sa_count.max(0) {
            let Some(sa) = doc.sa.get((sa_base + b) as usize) else {
                continue;
            };
            let base = sa.s8.first().copied().unwrap_or(0);
            let seq = timeline(doc, base);
            if seq.is_empty() {
                continue;
            }
            let (ia, ib, u) = sample_at(doc, &seq, time);
            let s8 = &doc.s8[seq[ia]];
            let flags = flags_of(&s8.bits);
            // The mix mode comes from s8.in_s7 (quad.rs: matrix_mix_id = s8.in_s7),
            // with the semantics of f_700058c0a0 / sceneDraw.mixS7: 0 hold / 1 linear / 2 Catmull-Rom.
            let mix_id = s8.in_s7;
            let prev_i = if ia > 0 { seq[ia - 1] } else { seq[ia] };
            let next2_i = if ib + 1 < seq.len() {
                seq[ib + 1]
            } else {
                seq[ib]
            };
            let s7_of = |k: usize| doc.s8.get(k).and_then(|x| doc.s7.get(x.s7 as usize));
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
                |p: &Vec<f32>, a: &Vec<f32>, b: &Vec<f32>, c: &Vec<f32>, k: usize, d: f32| {
                    mix_val(
                        *p.get(k).unwrap_or(&d),
                        *a.get(k).unwrap_or(&d),
                        *b.get(k).unwrap_or(&d),
                        *c.get(k).unwrap_or(&d),
                        u,
                        w,
                        mix_id,
                    )
                };
            let mv: Vec<f32> = (0..3)
                .map(|k| pick4(&s7p.move_, &s7a.move_, &s7b.move_, &s7c.move_, k, 0.0))
                .collect();
            let rt: Vec<f32> = (0..3)
                .map(|k| pick4(&s7p.rotate, &s7a.rotate, &s7b.rotate, &s7c.rotate, k, 0.0))
                .collect();
            let sc: Vec<f32> = (0..2)
                .map(|k| pick4(&s7p.scale, &s7a.scale, &s7b.scale, &s7c.scale, k, 1.0))
                .collect();
            // Row vector convention (f_700058d188 + f_700058e014): x' = m0*x + m4*y + m12
            let m = formats::mbs::matrix::engine_matrix(
                &mv,
                &rt,
                &sc,
                flags & 0x01 != 0,
                flags & 0x02 != 0,
            );
            let (m0, m1, m4, m5, m12, m13) = (m[0], m[1], m[4], m[5], m[12], m[13]);

            // s7.fog = #RRGGBBAA: whole-frame tint + alpha (parseColor -> tint/alpha in the reference implementation).
            // Multiplied with the OSB particle Color, both are multiplicative; colour and matrix share mix_id.
            let cp = parse_color(&s7p.fog);
            let ca = parse_color(&s7a.fog);
            let cb = parse_color(&s7b.fog);
            let cc = parse_color(&s7c.fog);
            let frame_tint = [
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
                    continue;
                }
                let s0k = s4.s0s1s2.first().copied().unwrap_or(-1);
                let s1k = s4.s0s1s2.get(1).copied().unwrap_or(-1);
                let s2k = s4.s0s1s2.get(2).copied().unwrap_or(-1);
                // s4.bits & 0x04 = no texture (quad.rs: s4_flags('tex')), fill the block with the fog colour
                let solid = flags_of(&s4.bits) & 0x04 != 0;
                let Some(xy_src) = (s2k >= 0)
                    .then(|| doc.s2.get(s2k as usize))
                    .flatten()
                    .filter(|v| v.len() >= 8)
                else {
                    continue;
                };
                let uv_src: Option<&Vec<f32>> = if solid {
                    None
                } else {
                    match (s1k >= 0)
                        .then(|| doc.s1.get(s1k as usize))
                        .flatten()
                        .filter(|v| v.len() >= 8)
                    {
                        Some(v) => Some(v),
                        None => continue,
                    }
                };
                let tex = s4.tex.max(0) as usize;
                if !solid && tex >= sources[si].texs.len() {
                    continue;
                }
                // s1 may be a normalised UV or a pixel coordinate (the sceneDraw.srcUvs rule)
                let (uv_div_w, uv_div_h) = match (&uv_src, solid) {
                    (Some(uv), false) if uv.iter().take(8).any(|v| *v > 1.0) => {
                        let t = &sources[si].texs[tex];
                        (t.w as f32, t.h as f32)
                    }
                    _ => (1.0f32, 1.0f32),
                };
                let fog = fog_verts((s0k >= 0).then(|| doc.s0.get(s0k as usize)).flatten());
                let mut uv = [[0.0f32; 2]; 4];
                let mut xy = [[0.0f32; 2]; 4];
                for v in 0..4 {
                    if let Some(src) = &uv_src {
                        uv[v] = [src[v * 2] / uv_div_w, src[v * 2 + 1] / uv_div_h];
                    }
                    let x = m0 * xy_src[v * 2] as f64 + m4 * xy_src[v * 2 + 1] as f64 + m12;
                    let y = m1 * xy_src[v * 2] as f64 + m5 * xy_src[v * 2 + 1] as f64 + m13;
                    let sx = if use_scale { pl.scale[0] } else { 1.0 };
                    let sy = if use_scale { pl.scale[1] } else { 1.0 };
                    let lx = x as f32 * sx * bx;
                    let ly = y as f32 * sy * by;
                    let rx = lx * cos - ly * sin;
                    let ry = lx * sin + ly * cos;
                    let wx = pl.pos[0] + rx;
                    let wy = pl.pos[1] + ry;
                    xy[v] = [wx + shift[0], wy + shift[1]];
                    minx = minx.min(xy[v][0]);
                    maxx = maxx.max(xy[v][0]);
                    // Vertical union for framing: no parallax offset (otherwise centring cancels the parallax)
                    frame_lo = frame_lo.min(wy);
                    frame_hi = frame_hi.max(wy);
                }
                quads.push(Quad {
                    order: pi,
                    src: si,
                    tex,
                    solid,
                    uv,
                    xy,
                    fog,
                    tint: [
                        pl.color[0] * frame_tint[0],
                        pl.color[1] * frame_tint[1],
                        pl.color[2] * frame_tint[2],
                        pl.color[3] * frame_tint[3],
                    ],
                    additive: s4.blend == 1 && use_additive,
                });
            }
        }
        if minx.is_finite() {
            periods[pi] = maxx - minx;
        }
        let n = quads.len() - before;
        if n == 0 && std::env::var("VERBOSE").is_ok() {
            println!("  (empty) {} / {}", pl.name, mbs);
        }
    }

    println!(
        "\ntotal quads {} (place rows {}: bound by name {by_name}, by order {by_order}, missing layer {skipped_layer})",
        quads.len(),
        places.len()
    );
    if quads.is_empty() {
        eprintln!("nothing to draw");
        std::process::exit(1);
    }

    // ---- Rasterise ----
    let vw = 1280.0f64;
    let vh = 720.0f64;
    let (wx0, wx1) = (-vw * 0.5, vw * 0.5);
    let cy = if frame_lo.is_finite() && frame_hi > frame_lo {
        ((frame_lo + frame_hi) * 0.5) as f64
    } else {
        0.0
    };
    let (wy0, wy1) = (cy - vh * 0.5, cy + vh * 0.5);
    let out_w = 1280u32;
    let out_h = 720u32;
    println!("viewport y = [{wy0:.1}, {wy1:.1}] (content union [{frame_lo:.1}, {frame_hi:.1}])");

    let bg = if std::env::var("DEBUG_COVER").is_ok() {
        Rgba([255, 0, 255, 255])
    } else {
        Rgba([0, 0, 0, 255])
    };
    let mut canvas: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_pixel(out_w, out_h, bg);

    let mut sorted: Vec<&Quad> = quads.iter().collect();
    sorted.sort_by_key(|q| q.order);

    let mut drawn = 0usize;
    let mut culled = 0usize;

    for q in sorted {
        let fallback;
        let tex = match sources[q.src].texs.get(q.tex) {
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
        let (qminx, qmaxx) = {
            let mut a = f32::MAX;
            let mut b = f32::MIN;
            for v in 0..4 {
                a = a.min(q.xy[v][0]);
                b = b.max(q.xy[v][0]);
            }
            (a, b)
        };
        let period = periods[q.order] as f64;
        let tiles: Vec<f64> = if tile && period > 1.0 && period < vw {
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
                // World bbox -> output pixel bbox; walk pixels and invert to world coordinates so adjacent quads
                // cannot each drop half a row and leave full-width horizontal lines.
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
                        let (px, py) = (ix as i32, iy as i32);
                        let w0 = ((pb[0] - fx) * (pc[1] - fy) - (pc[0] - fx) * (pb[1] - fy)) / area;
                        let w1 = ((pc[0] - fx) * (pa[1] - fy) - (pa[0] - fx) * (pc[1] - fy)) / area;
                        let w2 = 1.0 - w0 - w1;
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
                        let mut fog = [0.0f32; 4];
                        for ch in 0..4 {
                            fog[ch] = (w0 * q.fog[a][ch] as f64
                                + w1 * q.fog[b][ch] as f64
                                + w2 * q.fog[c][ch] as f64)
                                as f32
                                * q.tint[ch];
                        }
                        if fog[3] <= 0.002 {
                            culled += 1;
                            continue;
                        }
                        let (sr, sg, sb, alpha) = if q.solid {
                            // No texture: fog * tint is the fill colour (the fog already carries the tint)
                            (fog[0] * 255.0, fog[1] * 255.0, fog[2] * 255.0, fog[3])
                        } else {
                            let tx = ((u * tex.w as f32) as u32).min(tex.w - 1);
                            let ty = ((v * tex.h as f32) as u32).min(tex.h - 1);
                            let o = ((ty * tex.w + tx) * 4) as usize;
                            (
                                tex.px[o] as f32 * fog[0],
                                tex.px[o + 1] as f32 * fog[1],
                                tex.px[o + 2] as f32 * fog[2],
                                tex.px[o + 3] as f32 / 255.0 * fog[3],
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

    println!("wrote {drawn} pixels, culled {culled} by fog/alpha");
    match canvas.save(out_path) {
        Ok(()) => println!("written {out_path}"),
        Err(e) => eprintln!("save failed: {e}"),
    }
}
