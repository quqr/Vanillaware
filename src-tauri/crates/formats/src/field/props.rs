use crate::mbs;

use super::render::{turn, MODEL_UNIT};
use super::types::{Layer, SCALE_UNIT};

#[derive(Clone, Copy)]
pub struct Piece {
    pub page: usize,
    pub dst: [(f32, f32); 4],
    pub uv: [(f32, f32); 4],
    pub color: [u8; 4],
}

/// One entry per skeleton of the paired `.mbs` at the rest pose (clock 0):
/// every prop is drawn with its own `s7` transform applied.
pub fn props(quad: &mbs::Quad) -> Vec<Vec<Piece>> {
    props_at(quad, 0)
}

pub fn props_at(quad: &mbs::Quad, clock: u64) -> Vec<Vec<Piece>> {
    (0..quad.skeleton.len())
        .map(|index| prop_at(quad, index, clock))
        .collect()
}

pub fn prop_at(quad: &mbs::Quad, index: usize, clock: u64) -> Vec<Piece> {
    match quad.skeleton.get(index) {
        Some(mbs::quad::Pad::Filled(skeleton)) => skeleton_pieces(quad, skeleton, clock),
        _ => Vec::new(),
    }
}

/// Pose of one animation at the engine clock. A tick is 1/60 s and advances the
/// clock by 1000 units; a timeline entry's `time` counts 60 Hz frames, so it is
/// multiplied by 1000 to compare. `matrix_mix_id` says how to reach the next key:
/// 0 holds the key, 1 blends, 2 is the engine's Catmull-Rom (treated as blend
/// here: the difference only shows on curves that overshoot).
fn pose_matrix(animation: &mbs::quad::Animation, index: usize, clock: u64) -> Option<[f64; 16]> {
    let timeline = &animation.timeline;
    let current = timeline.get(index)?;
    let flags = mbs::quad::hexdec(&current.debug);
    let mut move_ = current.transform.move_;
    let mut rotate = current.transform.rotate;
    let mut scale = current.transform.scale;

    if let Some(next) = timeline.get(index + 1) {
        let span = ((next.time - current.time).max(1) * 1000) as f32;
        let elapsed = clock.saturating_sub(current.time.max(0) as u64 * 1000) as f32;
        let mut t = if current.matrix_mix_id == 0 {
            0.0
        } else {
            elapsed / span
        };
        if current.in_rate > 1 {
            let steps = current.in_rate as f32;
            t = (t * steps).floor() / steps;
        }
        let t = t.clamp(0.0, 1.0);
        for axis in 0..3 {
            move_[axis] = blend(current.transform.move_[axis], next.transform.move_[axis], t);
            rotate[axis] = blend(
                current.transform.rotate[axis],
                next.transform.rotate[axis],
                t,
            );
        }
        for axis in 0..2 {
            scale[axis] = blend(current.transform.scale[axis], next.transform.scale[axis], t);
        }
    }

    Some(mbs::matrix::engine_matrix(
        &move_,
        &rotate,
        &scale,
        flags & 0x01 != 0,
        flags & 0x02 != 0,
    ))
}

/// Index of the key that is in force at `clock`; the last key holds forever.
fn timeline_index(animation: &mbs::quad::Animation, clock: u64) -> Option<usize> {
    if animation.timeline.is_empty() {
        return None;
    }
    Some(
        animation
            .timeline
            .partition_point(|entry| entry.time.max(0) as u64 * 1000 <= clock)
            .saturating_sub(1),
    )
}

fn blend(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

fn skeleton_pieces(quad: &mbs::Quad, skeleton: &mbs::quad::Skeleton, clock: u64) -> Vec<Piece> {
    let mut out = Vec::new();
    for bone in &skeleton.bone {
        if bone.attach.kind != "animation" {
            continue;
        }
        let Some(mbs::quad::Pad::Filled(animation)) = quad.animation.get(bone.attach.id as usize)
        else {
            continue;
        };
        let Some(index) = timeline_index(animation, clock) else {
            continue;
        };
        let Some(matrix) = pose_matrix(animation, index, clock) else {
            continue;
        };
        let entry = &animation.timeline[index];
        let Some(attach) = &entry.attach else {
            continue;
        };
        let Some(frame) = frame_of(quad, &attach.kind, attach.id) else {
            continue;
        };
        out.extend(pieces(quad, frame).into_iter().map(|mut piece| {
            for point in piece.dst.iter_mut() {
                *point = place(&matrix, *point);
            }
            piece
        }));
    }
    out
}

fn frame_of(quad: &mbs::Quad, kind: &str, id: i64) -> Option<usize> {
    match kind {
        "slot" => match quad.slot.get(id as usize) {
            Some(mbs::quad::Pad::Filled(slot)) => frame_of(quad, &slot[0].kind, slot[0].id),
            _ => None,
        },
        "keyframe" => Some(id as usize),
        _ => None,
    }
}

fn place(matrix: &[f64; 16], point: (f32, f32)) -> (f32, f32) {
    let x = f64::from(point.0);
    let y = f64::from(point.1);
    let out_x = x * matrix[0] + y * matrix[4] + matrix[12];
    let out_y = x * matrix[1] + y * matrix[5] + matrix[13];
    (out_x as f32, out_y as f32)
}

pub fn pieces(quad: &mbs::Quad, frame: usize) -> Vec<Piece> {
    let Some(mbs::quad::Pad::Filled(keyframe)) = quad.keyframe.get(frame) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for cell in &keyframe.layer {
        let mbs::quad::Pad::Filled(layer) = cell else {
            continue;
        };
        let Some(page) = layer.tex_id.filter(|page| *page >= 0) else {
            continue;
        };
        if layer.dstquad.len() < 8 {
            continue;
        }
        let source = layer
            .srcquad
            .clone()
            .unwrap_or_else(|| vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0]);
        if source.len() < 8 {
            continue;
        }
        let mut dst = [(0.0f32, 0.0f32); 4];
        let mut uv = [(0.0f32, 0.0f32); 4];
        for corner in 0..4 {
            dst[corner] = (layer.dstquad[corner * 2], layer.dstquad[corner * 2 + 1]);
            uv[corner] = (source[corner * 2], source[corner * 2 + 1]);
        }
        let color = match &layer.fogquad {
            Some(mbs::v55::FogQuad::One(text)) => parse_color(text),
            Some(mbs::v55::FogQuad::Four(list)) => parse_color(&list[0]),
            None => [255, 255, 255, 255],
        };
        out.push(Piece {
            page: page as usize,
            dst,
            uv,
            color,
        });
    }
    out
}

fn parse_color(text: &str) -> [u8; 4] {
    let digits: Vec<u8> = text
        .trim_start_matches('#')
        .bytes()
        .filter_map(|byte| (byte as char).to_digit(16).map(|digit| digit as u8))
        .collect();
    if digits.len() < 8 {
        return [255, 255, 255, 255];
    }
    [
        digits[0] * 16 + digits[1],
        digits[2] * 16 + digits[3],
        digits[4] * 16 + digits[5],
        digits[6] * 16 + digits[7],
    ]
}

pub fn piece_corners(layer: &Layer, dst: [(f32, f32); 4]) -> [(f32, f32); 4] {
    let scale_x = layer.scale_x as f32 * SCALE_UNIT;
    let scale_y = layer.scale_y as f32 * SCALE_UNIT;

    let mut out = [(0.0f32, 0.0f32); 4];
    for (slot, (x, y)) in dst.iter().enumerate() {
        out[slot] = turn(layer, x * MODEL_UNIT * scale_x, -y * MODEL_UNIT * scale_y);
    }
    out
}

pub fn model_bounds(layer: &Layer, list: &[Piece]) -> Option<[f32; 4]> {
    let mut low = (f32::MAX, f32::MAX);
    let mut high = (f32::MIN, f32::MIN);
    for piece in list {
        for (x, y) in piece_corners(layer, piece.dst) {
            low = (low.0.min(x), low.1.min(y));
            high = (high.0.max(x), high.1.max(y));
        }
    }
    if low.0 > high.0 {
        return None;
    }
    Some([
        layer.center_x + low.0,
        layer.center_y + low.1,
        layer.center_x + high.0,
        layer.center_y + high.1,
    ])
}

pub fn tint(color: u32) -> [u8; 4] {
    [
        color as u8,
        (color >> 8) as u8,
        (color >> 16) as u8,
        (color >> 24) as u8,
    ]
}

pub fn shade(base: u32, color: [u8; 4]) -> [u8; 4] {
    let layer = tint(base);
    let mut out = [0u8; 4];
    for channel in 0..4 {
        out[channel] = (layer[channel] as u32 * color[channel] as u32 / 255) as u8;
    }
    out
}
