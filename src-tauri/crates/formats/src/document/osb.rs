mod doc;
mod scene;

pub use doc::build;
pub use scene::{resources, scene};

const NODE_HEADER: usize = 0x10;
pub(crate) const BODY_PREFIX: usize = 0x52;
pub(crate) const MODEL_COMMON: usize = BODY_PREFIX + 0x44;
pub(crate) const ANIME_COMMON: usize = BODY_PREFIX + 0x11;
pub(crate) const MAX_DEPTH: usize = 64;
pub(crate) const MAX_CHILDREN: u32 = 4096;

const NODE_NAMES: &[(u32, &str)] = &[
    (2, "tree_root"),
    (5, "stage"),
    (6, "lane"),
    (7, "layer"),
    (8, "floor"),
    (9, "model"),
    (10, "particle"),
    (11, "anime"),
    (12, "camera_event"),
    (14, "mirror"),
    (15, "trigger"),
    (18, "shade"),
    (19, "light"),
    (20, "fog"),
    (21, "marker"),
    (22, "draw_area"),
    (23, "route"),
    (24, "postfx"),
];

pub(crate) fn node_name(type_id: u32) -> &'static str {
    NODE_NAMES
        .iter()
        .find(|(id, _)| *id == type_id)
        .map(|(_, name)| *name)
        .unwrap_or("unknown")
}
