// Sampling and placement helpers shared by the mbs_render3 phases.

use formats::mbs::v55::FogQuad;

pub(crate) struct Quad {
    /// Draw order (line number in place.txt, i.e. the OSB tree order)
    pub(crate) order: usize,
    pub(crate) tex: usize,
    pub(crate) uv: [[f32; 2]; 4],
    pub(crate) xy: [[f32; 2]; 4],
    /// Per-vertex RGBA fog (0..1), all ones by default
    pub(crate) fog: [[f32; 4]; 4],
    /// RGBA tint from s7.fog (tint + alpha in the reference implementation)
    pub(crate) tint: [f32; 4],
    /// s4.bits & 0x04: no texture, fill with the fog colour (s4_flags('tex') in quad.rs)
    pub(crate) solid: bool,
    /// Additive only when s4.blend == 1 and explicitly enabled
    pub(crate) additive: bool,
}

/// One place.txt line: where one mbs layer sits in the world.
pub(crate) struct Place {
    pub(crate) name: String,
    pub(crate) pos: [f32; 2],
    pub(crate) scale: [f32; 2],
    pub(crate) rot_z: f32,
    pub(crate) rev_x: bool,
    pub(crate) rev_y: bool,
    pub(crate) scroll: [f32; 2],
    pub(crate) loop_x: f32,
}

pub(crate) fn parse_color(s: &str) -> [f32; 4] {
    let h = s.trim_start_matches('#');
    if h.len() < 6 {
        return [1.0; 4];
    }
    let get = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(255) as f32 / 255.0;
    let a = if h.len() >= 8 { get(6) } else { 1.0 };
    [get(0), get(2), get(4), a]
}

pub(crate) fn fog_verts(f: Option<&FogQuad>) -> [[f32; 4]; 4] {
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

pub(crate) fn flags_of(bits: &str) -> u64 {
    u64::from_str_radix(bits.trim_start_matches("0x"), 16).unwrap_or(0)
}

/// Fold an offset back into [-p/2, p/2), the wrap period of loopX.
///
/// loopX is the modulus after which a scroll wraps (the LoopX field of an OSB lane,
/// measured as 1280 = viewport width). Taking the offset modulo keeps an endless pan
/// on screen, instead of duplicating a single-instance sun glow the way "tile copy" would.
pub(crate) fn wrap_period(v: f32, p: f32) -> f32 {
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
pub(crate) fn spline_weights(t: f32) -> [f32; 4] {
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
pub(crate) fn mix_val(p: f32, a: f32, b: f32, c: f32, t: f32, w: [f32; 4], mix_id: i64) -> f32 {
    match mix_id {
        1 => a + (b - a) * t,
        2 => p * w[0] + a * w[1] + b * w[2] + c * w[3],
        _ => a,
    }
}

pub(crate) struct Tex {
    pub(crate) w: u32,
    pub(crate) h: u32,
    pub(crate) px: Vec<u8>,
}

/// Expand one bone timeline with the loop/last bits of s8 (same as sas8_loop in quad.rs).
pub(crate) fn timeline(doc: &formats::mbs::V55, base: i64) -> Vec<usize> {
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
pub(crate) fn sample_at(doc: &formats::mbs::V55, seq: &[usize], t: f64) -> (usize, usize, f32) {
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

pub(crate) fn load_places(path: &str) -> Vec<Place> {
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
