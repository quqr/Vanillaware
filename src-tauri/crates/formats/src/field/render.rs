use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::mbs;
use crate::raster::{paint_quad, Page, Raster};

use super::catalog::{fit, gather, scope_span};
use super::parse::{ext_blocks, ext_center, ground_quads, panels, Panel};
use super::props::{piece_corners, prop_at, shade, tint};
use super::types::{GroundQuad, Layer, Layout, Pair, ANGLE_UNIT, SCALE_UNIT};

pub type PairLoader<'a> = dyn Fn(&Pair) -> Option<(Vec<u8>, Vec<u8>)> + 'a;
/// What a render asks for beyond the window itself.
#[derive(Clone, Copy)]
pub struct Render {
    /// Engine clock in units of 1000 per 1/60 s tick; prop poses are sampled at it.
    pub clock: u64,
    /// Draw the ground tiles of every record that carries them.
    pub terrain: bool,
    /// Mix each layer towards its authored fog colour, as the engine's
    /// `g_FogColor` pass does.
    pub fog: bool,
}

impl Default for Render {
    fn default() -> Self {
        Self {
            clock: 0,
            terrain: false,
            fog: true,
        }
    }
}

pub struct Scene {
    pub raster: Raster,
    pub map: String,
    pub layers: usize,
    pub drawn: usize,
    pub models: usize,
    pub quads: usize,
    pub hollow: usize,
    pub missing: usize,
    pub tiles: usize,
    pub clock: u64,
    pub scale: f32,
    pub window: [f32; 4],
}

/// The fog a layer contributes: its `+0x1c` colour, whose alpha is the share of
/// the layer that the fog replaces. Zero alpha means the layer is untouched.
pub(crate) fn layer_fog(layer: &Layer, on: bool) -> [u8; 4] {
    if on {
        tint(layer.fog)
    } else {
        [0; 4]
    }
}

pub fn compose_window(
    bytes: &[u8],
    layout: &Layout,
    map: &str,
    x0: f32,
    width: f32,
    load: &PairLoader<'_>,
    max_side: u32,
) -> Option<Scene> {
    compose_window_with(
        bytes,
        layout,
        map,
        x0,
        width,
        load,
        max_side,
        Render::default(),
    )
}

pub fn compose_window_with(
    bytes: &[u8],
    layout: &Layout,
    map: &str,
    x0: f32,
    width: f32,
    load: &PairLoader<'_>,
    max_side: u32,
    render: Render,
) -> Option<Scene> {
    let width = width.max(1.0);
    let x1 = x0 + width;

    let layers = gather(layout, map, x0, x1);
    if layers.is_empty() {
        return None;
    }
    let (scale, min_y, max_y) = fit(&layers, width, max_side);
    let span_y = (max_y - min_y).max(1.0);

    let out_width = (width * scale).ceil().max(1.0) as u32;
    let out_height = (span_y * scale).ceil().max(1.0) as u32;
    let mut raster = Raster::new(out_width, out_height);

    let mut panel_cache: HashMap<usize, Vec<Panel>> = HashMap::new();
    let mut page_cache: HashMap<usize, Vec<(u32, u32, Vec<u8>)>> = HashMap::new();
    let mut model_cache: HashMap<usize, Option<mbs::Quad>> = HashMap::new();
    let mut drawn = 0usize;
    let mut models = 0usize;
    let mut quads = 0usize;
    let mut hollow = 0usize;
    let mut missing = 0usize;
    let mut tiles = 0usize;

    let mut order: Vec<&Layer> = layers;
    order.sort_by(|left, right| {
        right.min[2]
            .partial_cmp(&left.min[2])
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    if render.terrain {
        tiles = paint_terrain(
            bytes,
            layout,
            &mut raster,
            &load,
            &mut page_cache,
            &Canvas {
                left: x0,
                top: max_y,
                scale,
            },
            x0,
            x1,
        );
    }

    for layer in order {
        let Some(pair) = layout.pairs.get(layer.pair as usize) else {
            missing += 1;
            continue;
        };
        let key = layer.pair as usize;

        if !pair.is_panel() || layer.flags & 4 == 0 {
            let quad = model_cache.entry(key).or_insert_with(|| {
                load(pair)
                    .and_then(|(model, _)| mbs::parse_bytes(&model, MBS_TAG).ok())
                    .and_then(|v55| mbs::convert(&v55).ok())
            });
            let Some(quad) = quad else {
                missing += 1;
                continue;
            };
            let list = prop_at(quad, layer.panel as usize, render.clock);
            if list.is_empty() {
                hollow += 1;
                continue;
            }

            let pages = page_cache.entry(key).or_insert_with(|| {
                load(pair)
                    .and_then(|(_, texture)| decode_pages(&texture))
                    .unwrap_or_default()
            });
            let mut painted = 0usize;
            for piece in list {
                let Some((page_w, page_h, rgba)) = pages.get(piece.page) else {
                    continue;
                };
                let Some(page) = Page::new(*page_w, *page_h, rgba) else {
                    continue;
                };
                let corners = piece_corners(layer, piece.dst);
                let mut dst = [(0.0f32, 0.0f32); 4];
                for corner in 0..4 {
                    let world_x = layer.center_x + corners[corner].0;
                    let world_y = layer.center_y + corners[corner].1;
                    dst[corner] = ((world_x - x0) * scale, (max_y - world_y) * scale);
                }
                let tint = shade(layer.color, piece.color);
                paint_quad(
                    &mut raster,
                    dst,
                    piece.uv,
                    &page,
                    tint,
                    layer_fog(layer, render.fog),
                );
                painted += 1;
            }
            if painted == 0 {
                missing += 1;
            } else {
                models += 1;
                quads += painted;
            }
            continue;
        }

        let list = panel_cache.entry(key).or_insert_with(|| {
            load(pair)
                .map(|(model, _)| panels(&model))
                .unwrap_or_default()
        });
        let Some(panel) = list.get(layer.panel as usize) else {
            missing += 1;
            continue;
        };

        let pages = page_cache.entry(key).or_insert_with(|| {
            load(pair)
                .and_then(|(_, texture)| decode_pages(&texture))
                .unwrap_or_default()
        });
        let Some((page_w, page_h, rgba)) = pages.get(panel.page as usize) else {
            missing += 1;
            continue;
        };
        let Some(page) = Page::new(*page_w, *page_h, rgba) else {
            missing += 1;
            continue;
        };

        let target = (layer.center_x, layer.center_y);
        let tint = tint(layer.color);
        let quad = quad_corners(layer, panel);

        let mut dst = [(0.0f32, 0.0f32); 4];
        for corner in 0..4 {
            let world_x = target.0 + quad[corner].0;
            let world_y = target.1 + quad[corner].1;
            dst[corner] = ((world_x - x0) * scale, (max_y - world_y) * scale);
        }
        paint_quad(
            &mut raster,
            dst,
            panel.uv,
            &page,
            tint,
            layer_fog(layer, render.fog),
        );
        drawn += 1;
    }

    let total = drawn + models + hollow + missing;
    Some(Scene {
        raster,
        map: map.to_string(),
        layers: total,
        drawn,
        models,
        quads,
        hollow,
        missing,
        tiles,
        clock: render.clock,
        scale,
        window: [x0, min_y, x1, max_y],
    })
}

/// Both page space (`.mpd` panel corners) and model space (`.mbs` quads) put y
/// downwards, while the field world puts y upwards, so every corner is mirrored
/// into world orientation first and only then turned by the layer's roll and
/// tilted by its pitch.
pub(crate) fn turn(layer: &Layer, local_x: f32, local_y: f32) -> (f32, f32) {
    let (sin_roll, cos_roll) = (layer.roll as f32 * ANGLE_UNIT).sin_cos();
    let cos_pitch = (layer.pitch as f32 * ANGLE_UNIT).cos();
    (
        cos_roll * local_x + sin_roll * local_y,
        cos_pitch * (cos_roll * local_y - sin_roll * local_x),
    )
}

pub fn quad_corners(layer: &Layer, panel: &Panel) -> [(f32, f32); 4] {
    let mut low = (f32::MAX, f32::MAX);
    let mut high = (f32::MIN, f32::MIN);
    for corner in &panel.corners {
        low = (low.0.min(corner.0), low.1.min(corner.1));
        high = (high.0.max(corner.0), high.1.max(corner.1));
    }
    let centre = ((low.0 + high.0) * 0.5, (low.1 + high.1) * 0.5);

    let scale_x = layer.scale_x as f32 * SCALE_UNIT;
    let scale_y = layer.scale_y as f32 * SCALE_UNIT;

    let mut out = [(0.0f32, 0.0f32); 4];
    for (slot, corner) in panel.corners.iter().enumerate() {
        let local_x = (corner.0 - centre.0) * 0.5 * scale_x;
        let local_y = -(corner.1 - centre.1) * 0.5 * scale_y;
        out[slot] = turn(layer, local_x, local_y);
    }
    out
}

/// Only UNICORN OVERLORD ships a field background, so the mbs tag is fixed.
pub const MBS_TAG: &str = "swi_unic";
/// Model quads are authored in texels, so one model unit is one world unit at
/// scale 1 (a panel span is twice its texels, a model quad is not; ADR-0032).
pub const MODEL_UNIT: f32 = 1.0;

/// The whole layer set in one strip, for the minimap. No ground tiles and no
/// props: at this scale one pixel is tens of world units.
pub fn overview(
    bytes: &[u8],
    layout: &Layout,
    map: &str,
    load: &PairLoader<'_>,
    max_side: u32,
) -> Option<Scene> {
    let span = scope_span(layout, map)?;
    let width = (span[2] - span[0]).max(1.0);
    compose_window(bytes, layout, map, span[0], width, load, max_side)
}

pub(crate) struct Canvas {
    pub(crate) left: f32,
    pub(crate) top: f32,
    pub(crate) scale: f32,
}

impl Canvas {
    pub(crate) fn pixel(&self, x: f32, y: f32) -> (f32, f32) {
        ((x - self.left) * self.scale, (self.top - y) * self.scale)
    }
}

/// Ground tiles are 128-unit atlas rects that line the back of a record's tile.
/// A group block carries their placement outright, so it is read first; the
/// extension blocks keep the older geometry, which only gets used for a record
/// that has no group block at all.
///
/// A record without layers carries no resource pair of its own, so it inherits
/// the stage of the last record that did: the records are stored in tile order
/// and a stage runs over a contiguous block of tiles.
///
/// Every piece sits in the same 128-unit band, so depth is what decides the
/// picture: the band is painted far to near by the placement's z, which leaves
/// the near row showing.
pub(crate) fn paint_terrain(
    bytes: &[u8],
    layout: &Layout,
    raster: &mut Raster,
    load: &PairLoader<'_>,
    pages: &mut HashMap<usize, Vec<(u32, u32, Vec<u8>)>>,
    canvas: &Canvas,
    x0: f32,
    x1: f32,
) -> usize {
    let mut carry: Option<usize> = None;
    let mut pieces: Vec<(usize, GroundQuad)> = Vec::new();
    for record in &layout.records {
        let mut tally: HashMap<usize, usize> = HashMap::new();
        for layer in &record.layers {
            if layer.pair < 0 {
                continue;
            }
            let slot = layer.pair as usize;
            if layout.pairs.get(slot).map(Pair::is_panel).unwrap_or(false) {
                *tally.entry(slot).or_insert(0) += 1;
            }
        }
        if let Some((slot, _)) = tally.into_iter().max_by_key(|(_, count)| *count) {
            carry = Some(slot);
        }
        if record.ext_count == 0 && record.groups.is_empty() {
            continue;
        }
        if record.max[0] < x0 || record.min[0] > x1 {
            continue;
        }
        let Some(slot) = carry else {
            continue;
        };
        if layout.pairs.get(slot).is_none() {
            continue;
        }
        if !record.groups.is_empty() {
            for block in &record.groups {
                for quad in ground_quads(bytes, block) {
                    pieces.push((slot, quad));
                }
            }
            continue;
        }
        for (index, block) in ext_blocks(bytes, record).into_iter().enumerate() {
            let (world_x, world_z, _) = ext_center(record, index);
            let mut corners = [(0.0f32, 0.0f32); 4];
            let mut uv = [(0.0f32, 0.0f32); 4];
            for corner in 0..4 {
                let vertex = block.corners[corner];
                corners[corner] = (vertex.x, vertex.y);
                uv[corner] = (vertex.u, vertex.v);
            }
            pieces.push((
                slot,
                GroundQuad {
                    at: (world_x - 64.0, world_z - 64.0),
                    corners,
                    uv,
                    color: block.center.color,
                    tint: 0xffff_ffff,
                    fog: 0x00ff_ffff,
                },
            ));
        }
    }

    pieces.sort_by(|left, right| {
        right
            .1
            .at
            .1
            .partial_cmp(&left.1.at.1)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut drawn = 0usize;
    for (slot, quad) in pieces {
        if !pages.contains_key(&slot) {
            let Some(pair) = layout.pairs.get(slot) else {
                continue;
            };
            let list = load(pair)
                .and_then(|(_, texture)| decode_pages(&texture))
                .unwrap_or_default();
            pages.insert(slot, list);
        }
        let Some((page_w, page_h, rgba)) = pages.get(&slot).and_then(|list| list.first()) else {
            continue;
        };
        let Some(page) = Page::new(*page_w, *page_h, rgba) else {
            continue;
        };
        let mut dst = [(0.0f32, 0.0f32); 4];
        for corner in 0..4 {
            dst[corner] = canvas.pixel(quad.at.0 + quad.corners[corner].0, quad.corners[corner].1);
        }
        paint_quad(
            raster,
            dst,
            quad.uv,
            &page,
            shade(quad.tint, tint(quad.color)),
            tint(quad.fog),
        );
        drawn += 1;
    }
    drawn
}

pub(crate) fn decode_pages(texture: &[u8]) -> Option<Vec<(u32, u32, Vec<u8>)>> {
    let list = crate::ftx::decode_bytes(texture).ok()?;
    Some(
        list.into_iter()
            .map(|page| (page.width, page.height, page.rgba()))
            .collect(),
    )
}

pub fn read_pair(dir: &Path, pair: &Pair) -> Option<(Vec<u8>, Vec<u8>)> {
    let model = base_name(&pair.model)?;
    let texture = base_name(&pair.texture)?;
    let model = std::fs::read(dir.join(model)).ok()?;
    let texture = std::fs::read(dir.join(texture)).ok()?;
    Some((model, texture))
}

fn base_name(path: &str) -> Option<PathBuf> {
    let name = path.rsplit(['/', '\\']).next()?;
    if name.is_empty() {
        return None;
    }
    Some(PathBuf::from(name))
}
