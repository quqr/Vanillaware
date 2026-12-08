mod base;
mod data;
mod masks;
mod media;
mod mpd;
mod text;
mod voicespeak;

pub(crate) use base::{area_hue, hsv};
pub use base::{ColorMap, GrayMap, Projection, Section, Series};
pub use masks::{ucb_at, UcbMode};

pub fn project(bytes: &[u8], ext: &str) -> Option<Projection> {
    match ext {
        "drg" => Some(masks::drg(bytes)),
        "vs2" => Some(voicespeak::vs2(bytes)),
        "nnd" => Some(media::nnd(bytes)),
        "ucb" => Some(masks::ucb(bytes)),
        "scb" => Some(data::scb(bytes)),
        "inc" => Some(data::inc(bytes)),
        "mpd" => Some(mpd::mpd(bytes)),
        "ctb" => Some(data::ctb(bytes)),
        "fsb" => Some(media::fsb(bytes)),
        "acf" => Some(data::acf(bytes)),
        "ufb" => Some(masks::ufb(bytes)),
        "oeb" => Some(media::oeb(bytes)),
        "orb" => Some(text::orb(bytes)),
        "bst" => Some(data::bst(bytes)),
        "otm" => Some(text::otm(bytes)),
        "gsb" => Some(text::gsb(bytes)),
        "bin" => Some(text::bin(bytes)),
        _ => None,
    }
}
