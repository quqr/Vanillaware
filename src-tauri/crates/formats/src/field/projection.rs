use std::path::Path;

use crate::content::{ColorMap, Projection};

use super::catalog::{default_scope, default_window};
use super::parse::parse;
use super::play::Playback;
use super::render::{overview, read_pair, Render, Scene};
use super::types::{Layout, Pair, COLUMNS, ROWS};
use super::view::{row2, view_layout};

pub const WINDOW_DEFAULT: f32 = 3000.0;

pub fn view(bytes: &[u8], dir: Option<&Path>, max_side: u32) -> Projection {
    view_at(bytes, dir, None, None, WINDOW_DEFAULT, max_side)
}

pub fn view_at(
    bytes: &[u8],
    dir: Option<&Path>,
    map: Option<&str>,
    x0: Option<f32>,
    width: f32,
    max_side: u32,
) -> Projection {
    let Some(layout) = parse(bytes) else {
        let mut out = Projection::new("UFB · field background");
        out.note = Some("file is shorter than 0x88 bytes".to_string());
        return out;
    };
    view_layout(
        &layout,
        bytes,
        dir,
        map,
        x0,
        width,
        max_side,
        Render::default(),
    )
}

/// The whole layer set as one strip, wrapped as a projection so the content
/// pipeline can encode it.
pub fn overview_view(
    bytes: &[u8],
    layout: &Layout,
    dir: Option<&Path>,
    map: &str,
    max_side: u32,
) -> Projection {
    let mut out = Projection::new("UFB · field overview");
    let Some(dir) = dir else {
        out.note = Some("the file has no directory".to_string());
        return out;
    };
    let load = |pair: &Pair| read_pair(dir, pair);
    let Some(scene) = overview(bytes, layout, map, &load, max_side) else {
        out.note = Some(format!("layer set {map} has no layers"));
        return out;
    };
    out.color = Some(ColorMap {
        width: scene.raster.width,
        height: scene.raster.height,
        rgba: scene.raster.rgba.clone(),
        legend: format!(
            "Layer set {}: world x {}..{}, {} layers, 1 px = {:.1} world units.",
            scene.map,
            scene.window[0].round(),
            scene.window[2].round(),
            scene.layers,
            1.0 / scene.scale
        ),
    });
    out
}

/// Prepare a window for playback, defaulting the layer set and the left edge
/// exactly the way a view does.
#[allow(clippy::too_many_arguments)]
pub fn prepare_window(
    bytes: &[u8],
    layout: &Layout,
    dir: &Path,
    map: Option<&str>,
    x0: Option<f32>,
    width: f32,
    max_side: u32,
    render: Render,
) -> Option<Playback> {
    let width = width.clamp(400.0, 12000.0);
    let scope = map
        .map(str::to_string)
        .or_else(|| default_scope(layout, width).map(|(_, stage, _)| stage))?;
    let x0 = x0.unwrap_or_else(|| default_window(layout, &scope, width));
    let load = |pair: &Pair| read_pair(dir, pair);
    Playback::prepare(bytes, layout, &scope, x0, width, &load, max_side, render)
}

pub(crate) fn header(layout: &Layout) -> (Projection, Vec<Vec<String>>) {
    let mut out = Projection::new("UFB · field background");
    let counts = layout.counts;
    let derived = layout.derived;
    let total_names = layout.samples.len() + layout.group_names.len() + layout.names.len();

    out.note = Some(format!(
        "{} records on a {}×{} tile grid · {} layers ({} panel / {} model) · {} masks · {} pairs · {} strings",
        counts.records,
        COLUMNS,
        ROWS,
        derived.layers,
        derived.panel_layers,
        derived.model_layers,
        counts.masks,
        counts.pairs,
        total_names
    ));

    let rows = vec![
        row2("records", counts.records),
        row2("group blocks", counts.group_blocks),
        row2("objects", counts.objects),
        row2("model objects", counts.model_objects),
        row2("panel objects", counts.panel_objects),
        row2("area masks", counts.masks),
        row2("F records", counts.f_records),
        row2("u32 table", counts.words),
        row2("resource pairs", counts.pairs),
        row2("samples", counts.samples),
        row2("group names", counts.groups),
        row2("names", counts.names),
        vec![
            "tile grid".to_string(),
            format!("{} × {} = {}", COLUMNS, ROWS, COLUMNS as u64 * ROWS as u64),
        ],
        vec![
            "layers".to_string(),
            format!(
                "{} ({} panel, {} model)",
                derived.layers, derived.panel_layers, derived.model_layers
            ),
        ],
        vec![
            "group entries".to_string(),
            derived.group_entries.to_string(),
        ],
    ];
    (out, rows)
}

/// One scene as a projection: the picture plus the sentence that says what was
/// drawn, without the format tables.
pub fn scene_projection(scene: Scene, layout: &Layout) -> Projection {
    let (mut out, mut header_rows) = header(layout);
    out.color = Some(ColorMap {
        width: scene.raster.width,
        height: scene.raster.height,
        rgba: scene.raster.rgba.clone(),
        legend: scene_legend(&scene),
    });
    header_rows.push(vec!["layer set".to_string(), scene.map.clone()]);
    header_rows.push(vec![
        "world window".to_string(),
        format!(
            "x {}..{} · {} layers · {} panels · {} props ({}) · {} ground tiles",
            scene.window[0].round(),
            scene.window[2].round(),
            scene.layers,
            scene.drawn,
            scene.models,
            scene.quads,
            scene.tiles
        ),
    ]);
    out
}

/// What a rendered window is, in one sentence.
pub fn scene_legend(scene: &Scene) -> String {
    let mut legend = format!(
        "Layer set {}: {} layers inside the window, {} textured panels drawn, {} props drawn from {} model quads, {} prop layers with no art, {} unresolved. 1 px = {:.2} world units. World window x {}..{}, y {}..{} with y growing upwards. A panel layer names a quad of the paired .mpd and is textured from the paired .ftx; a prop layer names a skeleton of the paired .mbs, and that whole prop is posed at the engine clock (tick {}, 1/60 s each) and then placed. Both are kept as authored: page space and model space put y downwards, so every quad is mirrored into the upwards world before the layer's scale, roll and pitch are applied; they are painted far to near by z.",
        scene.map,
        scene.layers,
        scene.drawn,
        scene.models,
        scene.quads,
        scene.hollow,
        scene.missing,
        1.0 / scene.scale,
        scene.window[0].round(),
        scene.window[2].round(),
        scene.window[1].round(),
        scene.window[3].round(),
        scene.clock,
    );
    if scene.tiles > 0 {
        legend.push_str(&format!(
            " {} ground tiles are drawn behind the billboards: a group block lists each 128-unit atlas rect with the world cell it is pinned to, and the band is painted far to near so the near row shows. A record with no layers inherits the stage of the last record that had one.",
            scene.tiles
        ));
    }
    legend.push_str(" One tile record mixes layers from several layer sets, so the set is chosen first and only its layers are drawn. Stages of the same battlefield (.00P, .02P, .00F2 …) can be stacked, but the .01P kind is soft cloud: it covers the ground by design, so the viewer shows one set unless the scope names a whole battlefield (AC00).");
    legend
}
