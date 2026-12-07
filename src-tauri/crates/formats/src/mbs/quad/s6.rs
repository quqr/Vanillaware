use super::super::v55::{FogQuad, V55};
use super::{
    attach, bitflag_attr, field, hexdec, out_of_range, pad_vec, s4_at, set_at, Hitbox, HitboxLayer,
    Keyframe, KeyframeLayer, Pad, Quad,
};
use crate::Result;

pub(crate) fn s6_loop(v55: &V55, quad: &mut Quad) -> Result<()> {
    for (s6k, s6v) in v55.s6.iter().enumerate() {
        let flags = hexdec(&s6v.bits);

        // section keyframe
        let s4_base = field(&s6v.s4, 0);
        let s4_count = field(&s6v.s4, 1);
        let mut has_keyframe = false;
        if s4_count > 0 {
            let mut layer: Vec<Pad<KeyframeLayer>> = pad_vec(s4_count as usize);
            for (i, cell) in layer.iter_mut().enumerate() {
                let s4v = s4_at(v55, s4_base + i as i64)?;
                let flags4 = hexdec(&s4v.bits);
                if flags4 & 0x02 != 0 {
                    continue; // s4_flags('skip')
                }

                let s2v = v55
                    .s2
                    .get(field(&s4v.s0s1s2, 2) as usize)
                    .ok_or_else(|| out_of_range("s2", field(&s4v.s0s1s2, 2)))?
                    .clone();

                let mut data = KeyframeLayer {
                    debug: (s4v.bits.clone(), s4v.blend, s4v.color, s4v.attr.clone()),
                    dstquad: s2v,
                    blend_id: s4v.blend,
                    fogquad: None,
                    tex_id: None,
                    srcquad: None,
                    attribute: None,
                    colorize: None,
                };

                let s0k = field(&s4v.s0s1s2, 0);
                let s0v = v55
                    .s0
                    .get(s0k as usize)
                    .ok_or_else(|| out_of_range("s0", s0k))?;
                if !matches!(s0v, FogQuad::One(color) if color == "#ffffffff") {
                    data.fogquad = Some(s0v.clone());
                }

                if flags4 & 0x04 == 0 {
                    // s4_flags('tex')
                    data.tex_id = Some(s4v.tex);
                    let s1k = field(&s4v.s0s1s2, 1);
                    data.srcquad = Some(
                        v55.s1
                            .get(s1k as usize)
                            .ok_or_else(|| out_of_range("s1", s1k))?
                            .clone(),
                    );
                }

                let attr = hexdec(&s4v.attr);
                if attr > 0 {
                    data.attribute = Some(bitflag_attr(attr, "keyattr"));
                }
                if s4v.color > 0 {
                    data.colorize = Some(format!("COLOR_{:x}", s4v.color as u64));
                }

                *cell = Pad::Filled(data);
            }

            set_at(
                &mut quad.keyframe,
                s6k,
                Pad::Filled(Keyframe {
                    debug: s6v.bits.clone(),
                    name: format!("keyframe {s6k}"),
                    layer,
                    rect: s6v.rect.clone(),
                }),
            );
            has_keyframe = true;
        }

        // section hitbox
        let s5_base = field(&s6v.s5, 0);
        let s5_count = field(&s6v.s5, 1);
        let mut has_hitbox = false;
        if s5_count > 0 {
            let mut layer: Vec<Pad<HitboxLayer>> = pad_vec(s5_count as usize);
            for (i, cell) in layer.iter_mut().enumerate() {
                let s5v = v55
                    .s5
                    .get((s5_base + i as i64) as usize)
                    .ok_or_else(|| out_of_range("s5", s5_base + i as i64))?;
                let s3v = v55
                    .s3
                    .get(s5v.s3 as usize)
                    .ok_or_else(|| out_of_range("s3", s5v.s3))?;
                *cell = Pad::Filled(HitboxLayer {
                    debug: s5v.bits.clone(),
                    hitquad: s3v.rect.clone(),
                });
            }

            set_at(
                &mut quad.hitbox,
                s6k,
                Pad::Filled(Hitbox {
                    name: format!("hitbox {s6k}"),
                    layer,
                }),
            );
            has_hitbox = true;
        }

        if has_keyframe && has_hitbox {
            let id = s6k as i64;
            set_at(
                &mut quad.slot,
                s6k,
                Pad::Filled([attach("keyframe", id), attach("hitbox", id)]),
            );
        }

        let _ = flags;
    }
    Ok(())
}
