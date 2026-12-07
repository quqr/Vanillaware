pub const HEAD: usize = 0x88;
pub const RECORD_HEAD: usize = 0x24;
pub const LAYER: usize = 0x40;
pub const EXT: usize = 0x90;
pub const MASK_HEAD: usize = 0x3c;
pub const GROUP_HEAD: usize = 4;
pub const GROUP_ENTRY: usize = 0xf0;
/// A group block holds three parallel arrays per entry: four vertices (0x60),
/// four copies of one placement record (0x70) and four copies of one colour
/// pair (0x20).
pub const GROUP_QUAD: usize = 0x60;
pub const GROUP_PLACE: usize = 0x70;
/// Where the colour array starts, relative to the first entry.
pub const GROUP_TAIL: usize = GROUP_QUAD + GROUP_PLACE;
/// One entry of the colour array: a tint and a fog colour.
pub const GROUP_COLOUR: usize = 0x20;
pub const VERTEX: usize = 0x18;
pub const PANEL: usize = 0xa0;
pub const COLUMNS: usize = 138;
pub const ROWS: usize = 105;
pub const MASK_CELL: f32 = 32.0;
pub const GRID_COLUMNS: usize = 2199;
pub const GRID_ROWS: usize = 1311;
pub const WORLD_X0: f32 = -42480.0;
pub const WORLD_Z0: f32 = -18416.0;
pub const MASK_UNDERLAY: u16 = 0x4700;
pub const SAMPLE_NONE: u16 = 0x7ff;

pub const ANGLE_UNIT: f32 = std::f32::consts::PI / 32768.0;
pub const SCALE_UNIT: f32 = 1.0 / 4096.0;

#[derive(Clone, Copy, Default)]
pub struct Counts {
    pub records: u32,
    pub group_blocks: u32,
    pub objects: u32,
    pub model_objects: u32,
    pub panel_objects: u32,
    pub masks: u32,
    pub f_records: u32,
    pub words: u32,
    pub pairs: u32,
    pub samples: u32,
    pub groups: u32,
    pub names: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Vertex {
    pub x: f32,
    pub y: f32,
    pub u: f32,
    pub v: f32,
    pub color: u32,
}

#[derive(Clone, Copy, Default)]
pub struct Layer {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub color: u32,
    pub fog: u32,
    pub center_x: f32,
    pub center_z: f32,
    pub center_y: f32,
    pub pitch: i16,
    pub roll: i16,
    pub scale_x: u16,
    pub scale_y: u16,
    pub flags: u16,
    pub ext: u8,
    pub band: u8,
    pub slot: u8,
    pub angle: u16,
    pub pair: i32,
    pub panel: u16,
    pub sample: u16,
    pub at: usize,
}

/// One ground tile: a quad whose four corners are `corners`, plus an explicit
/// centre vertex so the atlas rect can bend instead of mapping affinely. The
/// sixth stored vertex is a repeat of `corners[0]` that closes the fan.
#[derive(Clone, Copy, Default)]
pub struct Ext {
    pub center: Vertex,
    pub corners: [Vertex; 4],
}

/// Ground tiles cover the record's tile on a 128-unit grid.
pub const TERRAIN_CELL: f32 = 128.0;

pub struct GroupBlock {
    pub at: usize,
    pub id: u16,
    pub slot: u8,
    pub count: u8,
}

/// One ground piece of a group block: four corners in the record's local space,
/// the world cell it is pinned to, and the two colours the block stores for it.
///
/// `tint` and `fog` use the same encoding as a layer's `+0x18` colour and
/// `+0x1c` fog: low 24 bits are RGB, the top byte is the alpha that doubles as
/// a switch (`0xffffff` = no fog). Both are written out once per vertex and the
/// four copies are always identical, so the piece carries a flat pair.
#[derive(Clone, Copy, Default)]
pub struct GroundQuad {
    pub at: (f32, f32),
    pub corners: [(f32, f32); 4],
    pub uv: [(f32, f32); 4],
    pub color: u32,
    pub tint: u32,
    pub fog: u32,
}

pub struct Record {
    pub index: usize,
    pub at: usize,
    pub size: usize,
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub column: u32,
    pub row: u32,
    pub layers: Vec<Layer>,
    pub ext_at: usize,
    pub ext_count: usize,
    pub groups: Vec<GroupBlock>,
    pub groups_at: usize,
}

#[derive(Clone, Copy)]
pub struct Mask {
    pub at: usize,
    pub world: [f32; 6],
    pub rect: [i32; 4],
    pub marked: u32,
    pub cells: u32,
    pub sample: u16,
    pub group: i16,
    pub flag: u16,
    pub id: u16,
    pub data: usize,
}

#[derive(Clone, Copy)]
pub struct FRecord {
    pub at: usize,
    pub rect: [f32; 4],
    pub tags: [u16; 4],
}

#[derive(Clone, Default)]
pub struct Pair {
    pub model: String,
    pub texture: String,
}

impl Pair {
    pub fn is_panel(&self) -> bool {
        self.model.to_ascii_uppercase().ends_with(".MPD")
    }
}

#[derive(Clone, Copy, Default)]
pub struct Derived {
    pub layers: u64,
    pub ext_blocks: u64,
    pub group_blocks: u64,
    pub group_entries: u64,
    pub panel_layers: u64,
    pub model_layers: u64,
}

pub struct Layout {
    pub counts: Counts,
    pub records: Vec<Record>,
    pub masks: Vec<Mask>,
    pub f_records: Vec<FRecord>,
    pub words: Vec<u32>,
    pub pairs: Vec<Pair>,
    pub samples: Vec<String>,
    pub group_names: Vec<String>,
    pub names: Vec<String>,
    pub derived: Derived,
    pub end: usize,
}

impl Layout {
    pub fn area_name(&self, mask: &Mask) -> Option<&str> {
        if mask.group < 0 {
            return None;
        }
        self.group_names
            .get(mask.group as usize)
            .map(String::as_str)
    }

    pub fn prop_name(&self, layer: &Layer) -> Option<&str> {
        if layer.sample == SAMPLE_NONE {
            return None;
        }
        self.samples.get(layer.sample as usize).map(String::as_str)
    }
}
