// Sampling and placement helpers shared by the scene tool phases.

use std::collections::HashMap;

use formats::mbs::v55::FogQuad;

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

pub(crate) struct Source {
    pub(crate) name: String,
    pub(crate) doc: formats::mbs::V55,
    pub(crate) texs: Vec<Tex>,
}

pub(crate) struct Quad {
    pub(crate) order: usize,
    pub(crate) src: usize,
    pub(crate) tex: usize,
    pub(crate) uv: [[f32; 2]; 4],
    pub(crate) xy: [[f32; 2]; 4],
    pub(crate) fog: [[f32; 4]; 4],
    /// The Color field of a particle node (#rrggbbaa), multiplied with the s0 fog
    pub(crate) tint: [f32; 4],
    /// s4.bits & 0x04: no texture, fill with the fog colour (s4_flags('tex') in quad.rs)
    pub(crate) solid: bool,
    pub(crate) additive: bool,
}

pub(crate) struct Place {
    pub(crate) name: String,
    pub(crate) mbs: Option<String>,
    pub(crate) pos: [f32; 2],
    pub(crate) scale: [f32; 2],
    pub(crate) rot_z: f32,
    pub(crate) rev_x: bool,
    pub(crate) rev_y: bool,
    pub(crate) scroll: [f32; 2],
    pub(crate) loop_x: f32,
    pub(crate) color: [f32; 4],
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

pub(crate) fn timeline(doc: &formats::mbs::V55, base: i64) -> Vec<usize> {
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

pub(crate) fn load_places(path: &str, default_mbs: Option<&str>) -> Vec<Place> {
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
