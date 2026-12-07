use image::{ImageBuffer, Rgba};

use super::sample::{Quad, Tex};

#[allow(clippy::too_many_arguments)]
pub(crate) fn paint(
    texs: &[Tex],
    quads: &[Quad],
    periods: &[f32],
    tile: bool,
    frame_lo: f32,
    frame_hi: f32,
    out_path: &str,
) {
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
