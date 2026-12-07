use std::collections::BTreeMap;

use super::base::{area_hue, hsv, put, ColorMap, Projection, Section};
use crate::document::rdr;
use crate::field::Panel;

#[derive(Clone, Copy)]
struct Extent {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

impl Extent {
    fn empty() -> Self {
        Self {
            x0: f32::MAX,
            y0: f32::MAX,
            x1: f32::MIN,
            y1: f32::MIN,
        }
    }

    fn add(&mut self, x: f32, y: f32) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        self.x0 = self.x0.min(x);
        self.y0 = self.y0.min(y);
        self.x1 = self.x1.max(x);
        self.y1 = self.y1.max(y);
    }

    fn is_empty(self) -> bool {
        self.x0 > self.x1 || self.y0 > self.y1
    }

    fn width(self) -> f32 {
        (self.x1 - self.x0).max(0.0)
    }

    fn height(self) -> f32 {
        (self.y1 - self.y0).max(0.0)
    }
}

fn stroke(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    a: (i32, i32),
    b: (i32, i32),
    color: [u8; 3],
) {
    let steps = (a.0 - b.0).abs().max((a.1 - b.1).abs()).max(1);
    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let x = (a.0 as f32 + (b.0 - a.0) as f32 * t).round() as i32;
        let y = (a.1 as f32 + (b.1 - a.1) as f32 * t).round() as i32;
        if x >= 0 && y >= 0 && (x as usize) < width && (y as usize) < height {
            put(rgba, (y as usize * width + x as usize) * 4, color);
        }
    }
}

/// One panel is a quad in page space (`corners`), its atlas rect (`uv`) and the
/// page it samples. Plotting every quad top-down shows how a background is
/// assembled: where the pieces overlap, and which page each one comes from.
/// Some MPDs reuse one world rectangle for every panel and only vary the atlas
/// rect (`AC00_00F2` is 64 quads of 256×256 over 2 pages, both pages tiling the
/// whole atlas the same way). A layout plot then collapses to a single square,
/// so plot the atlas - one horizontal band per page, so pages that share their
/// tiling stay comparable instead of hiding each other.
fn mpd_atlas(panels: &[Panel]) -> Option<ColorMap> {
    const WIDTH: usize = 512;
    const HEIGHT: usize = 512;
    if panels.is_empty() {
        return None;
    }
    let pages: std::collections::BTreeSet<u16> = panels.iter().map(|panel| panel.page).collect();
    let bands = pages.len().max(1);
    let band_height = HEIGHT / bands;
    if band_height < 8 {
        return None;
    }
    let slot = |page: u16| -> Option<usize> { pages.iter().position(|value| *value == page) };

    let mut depth = vec![0u16; WIDTH * HEIGHT];
    for panel in panels {
        let Some(band) = slot(panel.page) else {
            continue;
        };
        let top = band * band_height;
        let (mut u0, mut v0, mut u1, mut v1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for uv in &panel.uv {
            if !uv.0.is_finite() || !uv.1.is_finite() {
                continue;
            }
            u0 = u0.min(uv.0);
            v0 = v0.min(uv.1);
            u1 = u1.max(uv.0);
            v1 = v1.max(uv.1);
        }
        if u0 > u1 || v0 > v1 {
            continue;
        }
        let x0 = ((u0.clamp(0.0, 1.0) * WIDTH as f32) as usize).min(WIDTH - 1);
        let x1 = ((u1.clamp(0.0, 1.0) * WIDTH as f32) as usize).min(WIDTH - 1);
        let y0 = top + ((v0.clamp(0.0, 1.0) * band_height as f32) as usize).min(band_height - 1);
        let y1 = top + ((v1.clamp(0.0, 1.0) * band_height as f32) as usize).min(band_height - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                depth[y * WIDTH + x] = depth[y * WIDTH + x].saturating_add(1);
            }
        }
    }

    let mut rgba = vec![0u8; WIDTH * HEIGHT * 4];
    for index in 0..WIDTH * HEIGHT {
        let band = index / WIDTH / band_height.max(1);
        let color = if depth[index] == 0 {
            [12, 14, 20]
        } else {
            let ramp = 0.34 + 0.28 * (depth[index].min(4) as f32) / 4.0;
            let page = pages.iter().nth(band).copied().unwrap_or(0);
            hsv(area_hue(page as u32), 0.55, ramp)
        };
        put(&mut rgba, index * 4, color);
    }
    for panel in panels {
        let Some(band) = slot(panel.page) else {
            continue;
        };
        let top = band * band_height;
        let color = hsv(area_hue(panel.page as u32), 0.30, 0.98);
        let points: Vec<(i32, i32)> = panel
            .uv
            .iter()
            .map(|uv| {
                (
                    ((uv.0.clamp(0.0, 1.0) * WIDTH as f32) as i32).min(WIDTH as i32 - 1),
                    (top as i32
                        + ((uv.1.clamp(0.0, 1.0) * band_height as f32) as i32)
                            .min(band_height as i32 - 1)),
                )
            })
            .collect();
        for edge in 0..4 {
            stroke(
                &mut rgba,
                WIDTH,
                HEIGHT,
                points[edge],
                points[(edge + 1) % 4],
                color,
            );
        }
    }

    Some(ColorMap {
        width: WIDTH as u32,
        height: HEIGHT as u32,
        rgba,
        legend: format!(
            "Atlas usage instead of a layout: every panel shares the same world rectangle, so the map would collapse. One band per texture page, in page order from the top ({} band{}); inside a band u runs 0..1 to the right and v runs 0..1 downwards. Hue = page, brightness = panels covering that texel, bright outline = one panel's uv rect. {} panels.",
            bands,
            if bands == 1 { "" } else { "s" },
            panels.len(),
        ),
    })
}

fn mpd_layout(panels: &[Panel], extent: Extent) -> Option<ColorMap> {
    const MAX_SIDE: f32 = 640.0;
    if panels.is_empty() || extent.is_empty() {
        return None;
    }
    let span_x = extent.width().max(1.0);
    let span_y = extent.height().max(1.0);
    let scale = (MAX_SIDE / span_x).min(MAX_SIDE / span_y).max(0.001);
    let width = (((span_x * scale).round() as usize) + 1).clamp(2, 640);
    let height = (((span_y * scale).round() as usize) + 1).clamp(2, 640);
    let pixel = |x: f32, y: f32| -> (i32, i32) {
        (
            (((x - extent.x0) * scale) as i32).clamp(0, width as i32 - 1),
            (((y - extent.y0) * scale) as i32).clamp(0, height as i32 - 1),
        )
    };

    let mut depth = vec![0u16; width * height];
    let mut page = vec![0u16; width * height];
    for panel in panels {
        let top = panel.corners.iter().map(|c| c.1).fold(f32::MAX, f32::min);
        let bottom = panel.corners.iter().map(|c| c.1).fold(f32::MIN, f32::max);
        let (_, top_px) = pixel(0.0, top);
        let (_, bottom_px) = pixel(0.0, bottom);
        for py in top_px..=bottom_px {
            let world_y = extent.y0 + (py as f32 + 0.5) / scale;
            let (mut left, mut right) = (f32::MAX, f32::MIN);
            for edge in 0..4 {
                let a = panel.corners[edge];
                let b = panel.corners[(edge + 1) % 4];
                let spans =
                    (a.1 <= world_y && b.1 >= world_y) || (b.1 <= world_y && a.1 >= world_y);
                if !spans || (a.1 - b.1).abs() < 1e-6 {
                    continue;
                }
                let t = (world_y - a.1) / (b.1 - a.1);
                let x = a.0 + (b.0 - a.0) * t;
                left = left.min(x);
                right = right.max(x);
            }
            if left > right {
                continue;
            }
            let (first, _) = pixel(left, world_y);
            let (last, _) = pixel(right, world_y);
            for px in first..=last {
                let at = py as usize * width + px as usize;
                depth[at] = depth[at].saturating_add(1);
                page[at] = panel.page;
            }
        }
    }

    let mut rgba = vec![0u8; width * height * 4];
    for index in 0..width * height {
        let color = if depth[index] == 0 {
            [12, 14, 20]
        } else {
            let ramp = 0.30 + 0.28 * (depth[index].min(4) as f32) / 4.0;
            hsv(area_hue(page[index] as u32), 0.55, ramp)
        };
        put(&mut rgba, index * 4, color);
    }
    for panel in panels {
        let color = hsv(area_hue(panel.page as u32), 0.30, 0.98);
        let points: Vec<(i32, i32)> = panel
            .corners
            .iter()
            .map(|corner| pixel(corner.0, corner.1))
            .collect();
        for edge in 0..4 {
            stroke(
                &mut rgba,
                width,
                height,
                points[edge],
                points[(edge + 1) % 4],
                color,
            );
        }
    }

    Some(ColorMap {
        width: width as u32,
        height: height as u32,
        rgba,
        legend: format!(
            "Top view in page space: x runs {:.0}..{:.0} to the right, y runs {:.0}..{:.0} downwards, 1 px = {:.2} units. Hue = the texture page a panel samples (`texIndex` at +0x04), brightness = how many panels overlap that pixel, bright outline = one panel's four corners. {} panels from {} pages.",
            extent.x0,
            extent.x1,
            extent.y0,
            extent.y1,
            1.0 / scale,
            panels.len(),
            panels.iter().map(|panel| panel.page).collect::<std::collections::BTreeSet<_>>().len(),
        ),
    })
}

pub(crate) fn mpd(bytes: &[u8]) -> Projection {
    let panels = crate::field::panels(bytes);
    let version = rdr::u32_at(bytes, 0x10).unwrap_or(0);
    let count = rdr::u32_at(bytes, 0x14).unwrap_or(0) as usize;
    let payload = rdr::u32_at(bytes, 4).unwrap_or(0) as usize;
    let origin = rdr::u32_at(bytes, 8).unwrap_or(0) as usize;

    let mut out = Projection::new("MPD panel layout");
    if panels.is_empty() {
        out.note = Some(format!("no 0xA0 panel record; file {} B", bytes.len()));
        return out;
    }

    let mut pages: BTreeMap<u16, (usize, Extent, Extent)> = BTreeMap::new();
    let mut extent = Extent::empty();
    let mut area = 0.0f64;
    let mut outside_uv = 0usize;

    for panel in &panels {
        let mut box_ = Extent::empty();
        let mut uv_box = Extent::empty();
        for corner in &panel.corners {
            box_.add(corner.0, corner.1);
            extent.add(corner.0, corner.1);
        }
        let mut outside = false;
        for uv in &panel.uv {
            uv_box.add(uv.0, uv.1);
            if !(0.0..=1.0).contains(&uv.0) || !(0.0..=1.0).contains(&uv.1) {
                outside = true;
            }
        }
        if outside {
            outside_uv += 1;
        }
        area += (box_.width() as f64) * (box_.height() as f64);
        let entry = pages
            .entry(panel.page)
            .or_insert((0, Extent::empty(), Extent::empty()));
        entry.0 += 1;
        for corner in &panel.corners {
            entry.1.add(corner.0, corner.1);
        }
        for uv in &panel.uv {
            entry.2.add(uv.0, uv.1);
        }
    }

    let span = (extent.width().max(1.0) * extent.height().max(1.0)) as f64;
    let closure = origin + count * 0xa0 == bytes.len() && payload == count * 0xa0;
    out.note = Some(format!(
        "{} panels over {} pages · extent {:.0}×{:.0} units · quad area {:.2}× the extent{}",
        panels.len(),
        pages.len(),
        extent.width(),
        extent.height(),
        area / span,
        if closure {
            ""
        } else {
            " · layout does not close"
        }
    ));

    let header = vec![
        vec!["version (+0x10)".to_string(), version.to_string()],
        vec!["count (+0x14)".to_string(), count.to_string()],
        vec!["payload (+0x04)".to_string(), format!("{payload} B")],
        vec!["dataOffset (+0x08)".to_string(), format!("{origin:#x}")],
        vec!["record size".to_string(), "0xA0 bytes".to_string()],
        vec!["file size".to_string(), format!("{} B", bytes.len())],
        vec![
            "closure".to_string(),
            if closure {
                format!("{origin:#x} + {count} × 0xA0 == file length")
            } else {
                format!("{origin:#x} + {} × 0xA0 != {}", count, bytes.len())
            },
        ],
        vec![
            "uv outside 0..1".to_string(),
            format!("{outside_uv} panels"),
        ],
    ];
    out.sections
        .push(Section::new("Header", &["item", "value"], header, 7));

    let total = panels.len().max(1) as f64;
    let page_rows: Vec<Vec<String>> = pages
        .iter()
        .map(|(page, (count, world, uv))| {
            vec![
                page.to_string(),
                count.to_string(),
                format!("{:.1}%", 100.0 * *count as f64 / total),
                format!(
                    "({:.0}, {:.0})..({:.0}, {:.0})",
                    world.x0, world.y0, world.x1, world.y1
                ),
                format!("{:.0}×{:.0}", world.width(), world.height()),
                format!("({:.3}, {:.3})..({:.3}, {:.3})", uv.x0, uv.y0, uv.x1, uv.y1),
            ]
        })
        .collect();
    out.sections.push(Section::new(
        "Pages",
        &["page", "panels", "share", "world bbox", "size", "uv bbox"],
        page_rows,
        pages.len() as u64,
    ));

    let mut rows = Vec::new();
    for (index, panel) in panels.iter().take(300).enumerate() {
        let at = origin + index * 0xa0;
        let record = bytes.get(at..at + 0xa0).unwrap_or(&[]);
        let flags = rdr::u32_at(record, 0).unwrap_or(0);
        let name = record
            .get(0x68..0xa0)
            .map(rdr::c_string)
            .unwrap_or_default();
        let mut box_ = Extent::empty();
        let mut uv_box = Extent::empty();
        for corner in &panel.corners {
            box_.add(corner.0, corner.1);
        }
        for uv in &panel.uv {
            uv_box.add(uv.0, uv.1);
        }
        rows.push(vec![
            index.to_string(),
            panel.page.to_string(),
            format!("0x{flags:x}"),
            name,
            format!("({:.0}, {:.0})", box_.x0, box_.y0),
            format!("{:.0}×{:.0}", box_.width(), box_.height()),
            format!(
                "({:.3}, {:.3})..({:.3}, {:.3})",
                uv_box.x0, uv_box.y0, uv_box.x1, uv_box.y1
            ),
        ]);
    }
    out.sections.push(Section::new(
        "Panels",
        &["#", "page", "flags", "name", "origin", "size", "uv rect"],
        rows,
        panels.len() as u64,
    ));

    let distinct = panels
        .iter()
        .map(|panel| {
            let mut box_ = Extent::empty();
            for corner in &panel.corners {
                box_.add(corner.0, corner.1);
            }
            (
                box_.x0.round() as i32,
                box_.y0.round() as i32,
                box_.x1.round() as i32,
                box_.y1.round() as i32,
            )
        })
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    if distinct * 4 < panels.len() {
        out.title = "MPD panel atlas".to_string();
        out.color = mpd_atlas(&panels);
    } else {
        out.color = mpd_layout(&panels, extent);
    }
    out
}
