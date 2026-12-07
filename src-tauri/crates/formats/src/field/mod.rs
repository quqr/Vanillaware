pub mod catalog;
pub mod parse;
pub mod play;
pub mod projection;
pub mod props;
pub mod render;
pub mod types;
pub mod verify;
pub mod view;

pub use catalog::{
    default_scope, default_window, family, maps, matches, scope_span, stage, FieldMap, PropUse,
};
pub(crate) use catalog::{fit, gather};
pub use parse::{
    ext_blocks, ext_center, ext_grid, ground_quads, panels, parse, record_size, vertices, Panel,
};
pub use play::Playback;
pub use projection::{
    overview_view, prepare_window, scene_legend, scene_projection, view, view_at, WINDOW_DEFAULT,
};
pub use props::{
    model_bounds, piece_corners, pieces, prop_at, props, props_at, shade, tint, Piece,
};
pub use render::{
    compose_window, compose_window_with, overview, quad_corners, read_pair, PairLoader, Render,
    Scene, MBS_TAG, MODEL_UNIT,
};
pub(crate) use render::{decode_pages, layer_fog, paint_terrain, Canvas};
pub use types::{
    Counts, Derived, Ext, FRecord, GroundQuad, GroupBlock, Layer, Layout, Pair, Record, Vertex,
    ANGLE_UNIT, COLUMNS, EXT, GRID_COLUMNS, GRID_ROWS, GROUP_COLOUR, GROUP_ENTRY, GROUP_HEAD,
    GROUP_PLACE, GROUP_QUAD, GROUP_TAIL, HEAD, LAYER, MASK_CELL, MASK_HEAD, MASK_UNDERLAY, PANEL,
    RECORD_HEAD, ROWS, SAMPLE_NONE, SCALE_UNIT, TERRAIN_CELL, VERTEX, WORLD_X0, WORLD_Z0,
};
pub use verify::{area_image, checks, cross_check, grid_x, grid_y, rasterise, Check, Grid, Match};
pub use view::view_layout;
