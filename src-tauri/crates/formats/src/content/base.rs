pub(crate) const MAX_BIT_COLUMNS: usize = 768;

pub struct Section {
    pub title: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub total: u64,
}

impl Section {
    pub(crate) fn new(title: &str, columns: &[&str], rows: Vec<Vec<String>>, total: u64) -> Self {
        Self {
            title: title.to_string(),
            columns: columns.iter().map(|value| value.to_string()).collect(),
            rows,
            total,
        }
    }
}

pub(crate) fn fold_bits(
    values: &[u8],
    width: usize,
    max_columns: usize,
) -> (Vec<u8>, usize, usize) {
    let rows = values.len() / width.max(1);
    if rows == 0 {
        return (Vec::new(), width, 0);
    }
    let step = rows.div_ceil(max_columns).max(1);
    let columns = rows.div_ceil(step);
    let mut out = vec![0u8; columns * width];
    for row in 0..rows {
        let column = row / step;
        let source = row * width;
        for bit in 0..width {
            out[bit * columns + column] |= values[source + bit];
        }
    }
    (out, columns, width)
}

pub struct GrayMap {
    pub width: u32,
    pub height: u32,
    pub values: Vec<u8>,
    pub legend: String,
}

pub struct Series {
    pub label: String,
    pub points: Vec<f32>,
    pub note: Option<String>,
}

pub struct ColorMap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub legend: String,
}

pub struct Projection {
    pub title: String,
    pub note: Option<String>,
    pub sections: Vec<Section>,
    pub bitmap: Option<GrayMap>,
    pub color: Option<ColorMap>,
    pub series: Option<Series>,
    pub text: Option<Vec<String>>,
}

impl Projection {
    pub(crate) fn new(title: &str) -> Self {
        Self {
            title: title.to_string(),
            note: None,
            sections: Vec::new(),
            bitmap: None,
            color: None,
            series: None,
            text: None,
        }
    }
}

pub(crate) fn hsv(hue: f32, saturation: f32, value: f32) -> [u8; 3] {
    let sector = (hue.rem_euclid(360.0)) / 60.0;
    let chroma = value * saturation;
    let second = chroma * (1.0 - ((sector % 2.0) - 1.0).abs());
    let (red, green, blue) = match sector as u32 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let base = value - chroma;
    let scale = |channel: f32| (((channel + base) * 255.0).clamp(0.0, 255.0)) as u8;
    [scale(red), scale(green), scale(blue)]
}

pub(crate) fn area_hue(id: u32) -> f32 {
    (id as f32 * 137.508).rem_euclid(360.0)
}

pub(crate) fn class_hue(id: u32) -> f32 {
    (id as f32 * 137.508 + 90.0).rem_euclid(360.0)
}

pub(crate) fn put(rgba: &mut [u8], at: usize, color: [u8; 3]) {
    rgba[at] = color[0];
    rgba[at + 1] = color[1];
    rgba[at + 2] = color[2];
    rgba[at + 3] = 255;
}

pub(crate) fn push_bits(values: &mut Vec<u8>, word: u64, width: u32) {
    for bit in 0..width {
        let on = (word >> (width - 1 - bit)) & 1 == 1;
        values.push(if on { 255 } else { 0 });
    }
}
