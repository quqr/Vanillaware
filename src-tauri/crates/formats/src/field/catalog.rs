use std::collections::{HashMap, HashSet};

use super::types::{Layer, Layout, Pair, SAMPLE_NONE};

const PROP_ROWS: usize = 12;

pub fn stage(pair: &Pair) -> Option<String> {
    let name = pair.model.rsplit(['/', '\\']).next()?;
    let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name);
    if stem.is_empty() {
        return None;
    }
    Some(stem.to_ascii_uppercase())
}

pub fn family(pair: &Pair) -> Option<String> {
    let stem = stage(pair)?;
    let (head, _) = stem.split_once('_')?;
    if head.is_empty() {
        return None;
    }
    Some(head.to_string())
}

pub fn matches(scope: &str, pair: &Pair) -> bool {
    let scope = scope.to_ascii_uppercase();
    if scope.contains('_') {
        return stage(pair).as_deref() == Some(scope.as_str());
    }
    family(pair).as_deref() == Some(scope.as_str())
}

pub struct FieldMap {
    pub name: String,
    pub group: String,
    pub files: Vec<String>,
    pub pairs: Vec<usize>,
    pub layers: usize,
    pub models: usize,
    pub props: Vec<PropUse>,
    pub tiles: usize,
    pub window: [f32; 4],
}

pub struct PropUse {
    pub name: String,
    pub count: u32,
}

pub fn maps(layout: &Layout) -> Vec<FieldMap> {
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut out: Vec<FieldMap> = Vec::new();

    for (slot, pair) in layout.pairs.iter().enumerate() {
        let (Some(name), Some(group)) = (stage(pair), family(pair)) else {
            continue;
        };
        let at = match index.get(&name) {
            Some(at) => *at,
            None => {
                index.insert(name.clone(), out.len());
                out.push(FieldMap {
                    name,
                    group,
                    files: Vec::new(),
                    pairs: Vec::new(),
                    layers: 0,
                    models: 0,
                    props: Vec::new(),
                    tiles: 0,
                    window: [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
                });
                out.len() - 1
            }
        };
        out[at].pairs.push(slot);
        out[at].files.push(
            pair.model
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or(&pair.model)
                .to_string(),
        );
    }

    let mut tiles: Vec<HashSet<usize>> = vec![HashSet::new(); out.len()];
    let mut prop_counts: Vec<HashMap<String, u32>> = vec![HashMap::new(); out.len()];
    for record in &layout.records {
        let mut touched: HashSet<usize> = HashSet::new();
        for layer in &record.layers {
            if layer.pair < 0 {
                continue;
            }
            let Some(name) = layout.pairs.get(layer.pair as usize).and_then(stage) else {
                continue;
            };
            let Some(at) = index.get(&name) else {
                continue;
            };
            touched.insert(*at);
            let entry = &mut out[*at];
            entry.layers += 1;
            if layer.flags & 4 == 0 {
                entry.models += 1;
                if layer.sample != SAMPLE_NONE {
                    if let Some(prop) = layout.samples.get(layer.sample as usize) {
                        *prop_counts[*at].entry(prop.clone()).or_insert(0) += 1;
                    }
                }
            }
            entry.window[0] = entry.window[0].min(layer.min[0]);
            entry.window[1] = entry.window[1].min(layer.min[1]);
            entry.window[2] = entry.window[2].max(layer.max[0]);
            entry.window[3] = entry.window[3].max(layer.max[1]);
        }
        for at in touched {
            tiles[at].insert(record.index);
        }
    }
    for (at, set) in tiles.iter().enumerate() {
        out[at].tiles = set.len();
    }
    for (at, bucket) in prop_counts.into_iter().enumerate() {
        let mut list: Vec<PropUse> = bucket
            .into_iter()
            .map(|(name, count)| PropUse { name, count })
            .collect();
        list.sort_by(|left, right| {
            right
                .count
                .cmp(&left.count)
                .then_with(|| left.name.cmp(&right.name))
        });
        list.truncate(PROP_ROWS);
        out[at].props = list;
    }

    out.sort_by_key(|entry| std::cmp::Reverse(entry.layers));
    out
}

pub fn default_scope(layout: &Layout, width: f32) -> Option<(String, String, f32)> {
    let catalog = maps(layout);
    let mut groups: HashMap<String, (u64, String)> = HashMap::new();
    for entry in &catalog {
        let slot = groups
            .entry(entry.group.clone())
            .or_insert((0, entry.name.clone()));
        slot.0 += entry.layers as u64;
        if entry.layers > 0 && slot.1.is_empty() {
            slot.1 = entry.name.clone();
        }
    }
    let group = groups
        .iter()
        .max_by_key(|(_, (layers, _))| *layers)
        .map(|(name, _)| name.clone())?;
    let x0 = default_window(layout, &group, width);
    let best = catalog
        .iter()
        .filter(|entry| entry.group == group)
        .max_by_key(|entry| entry.layers)?;
    Some((group, best.name.clone(), x0))
}

pub fn default_window(layout: &Layout, map: &str, span: f32) -> f32 {
    let mut centers: Vec<f32> = Vec::new();
    for record in &layout.records {
        for layer in &record.layers {
            if layer.pair < 0 {
                continue;
            }
            let Some(pair) = layout.pairs.get(layer.pair as usize) else {
                continue;
            };
            if !matches(map, pair) {
                continue;
            }
            centers.push((layer.min[0] + layer.max[0]) * 0.5);
        }
    }
    if centers.is_empty() {
        return 0.0;
    }
    centers.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));

    let span = span.max(1.0);
    let (mut best_start, mut best_count) = (centers[0], 0usize);
    let mut tail = 0usize;
    for head in 0..centers.len() {
        while centers[head] - centers[tail] > span {
            tail += 1;
        }
        let count = head - tail + 1;
        if count > best_count {
            best_count = count;
            best_start = centers[tail];
        }
    }
    best_start - span * 0.1
}

/// Every layer of one layer set that can show up in `x0..x1`, in file order and
/// with duplicates dropped: a tile record repeats a layer verbatim across the
/// tiles it covers, and only one copy may be drawn.
pub(crate) fn gather<'a>(layout: &'a Layout, map: &str, x0: f32, x1: f32) -> Vec<&'a Layer> {
    let slots: HashSet<usize> = layout
        .pairs
        .iter()
        .enumerate()
        .filter(|(_, pair)| matches(map, pair))
        .map(|(slot, _)| slot)
        .collect();
    if slots.is_empty() {
        return Vec::new();
    }
    let mut layers: Vec<&Layer> = Vec::new();
    let mut seen: HashSet<[u32; 9]> = HashSet::new();
    for record in &layout.records {
        for layer in &record.layers {
            if layer.pair < 0 || !slots.contains(&(layer.pair as usize)) {
                continue;
            }
            if layer.max[0] < x0 || layer.min[0] > x1 {
                continue;
            }
            let key = [
                layer.pair as u32,
                layer.panel as u32,
                layer.sample as u32,
                layer.flags as u32,
                layer.ext as u32,
                layer.min[0].to_bits(),
                layer.min[1].to_bits(),
                layer.max[0].to_bits(),
                layer.max[1].to_bits(),
            ];
            if !seen.insert(key) {
                continue;
            }
            layers.push(layer);
        }
    }
    layers
}

/// Pixel scale and vertical window for a layer set. A window is tight in x, so
/// the scale comes from `max_side / width`; the height is capped at twice that
/// and squeezed if the layer stack is taller.
pub(crate) fn fit(layers: &[&Layer], width: f32, max_side: u32) -> (f32, f32, f32) {
    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;
    for layer in layers {
        let half = (layer.max[1] - layer.min[1]).abs() * 0.5;
        min_y = min_y.min(layer.center_y - half);
        max_y = max_y.max(layer.center_y + half);
    }
    let span_y = (max_y - min_y).max(1.0);
    let mut scale = max_side as f32 / width.max(1.0);
    if span_y * scale > max_side as f32 * 2.0 {
        scale = max_side as f32 * 2.0 / span_y;
    }
    (scale, min_y, max_y)
}

/// World box covered by every layer of one layer set: `x0, y0, x1, y1`.
pub fn scope_span(layout: &Layout, map: &str) -> Option<[f32; 4]> {
    let mut out: Option<[f32; 4]> = None;
    for record in &layout.records {
        for layer in &record.layers {
            if layer.pair < 0 {
                continue;
            }
            let Some(pair) = layout.pairs.get(layer.pair as usize) else {
                continue;
            };
            if !matches(map, pair) {
                continue;
            }
            let half = (layer.max[1] - layer.min[1]).abs() * 0.5;
            let box_ = out.get_or_insert([f32::MAX, f32::MAX, f32::MIN, f32::MIN]);
            box_[0] = box_[0].min(layer.min[0]);
            box_[1] = box_[1].min(layer.center_y - half);
            box_[2] = box_[2].max(layer.max[0]);
            box_[3] = box_[3].max(layer.center_y + half);
        }
    }
    out
}
