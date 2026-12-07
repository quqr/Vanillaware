use formats::field;
use formats::raster::{paint_quad, Page, Raster};

type Quad = [(f32, f32); 4];
type Panel = (u16, u16, Quad, Quad);

fn mpd_bytes(panels: &[Panel]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"MPD\0");
    bytes.extend_from_slice(&((panels.len() as u32) * 0xa0).to_le_bytes());
    bytes.extend_from_slice(&0x20u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&(panels.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    for (index, (page, rotation, corners, uv)) in panels.iter().enumerate() {
        bytes.extend_from_slice(&(index as u32).to_le_bytes());
        bytes.extend_from_slice(&page.to_le_bytes());
        bytes.extend_from_slice(&rotation.to_le_bytes());
        for corner in 0..4 {
            bytes.extend_from_slice(&corners[corner].0.to_le_bytes());
            bytes.extend_from_slice(&corners[corner].1.to_le_bytes());
            bytes.extend_from_slice(&0f32.to_le_bytes());
            bytes.extend_from_slice(&0xffff_ffffu32.to_le_bytes());
            bytes.extend_from_slice(&uv[corner].0.to_le_bytes());
            bytes.extend_from_slice(&uv[corner].1.to_le_bytes());
        }
        let mut name = [0u8; 0x38];
        name[..1].copy_from_slice(b"0");
        bytes.extend_from_slice(&name);
    }
    bytes
}

#[test]
fn panels_expose_the_atlas_page_and_uv() {
    let quads = [(
        3u16,
        1u16,
        [
            (-10.0f32, -20.0f32),
            (10.0, -20.0),
            (10.0, 20.0),
            (-10.0, 20.0),
        ],
        [(0.0f32, 0.0f32), (0.25, 0.0), (0.25, 0.5), (0.0, 0.5)],
    )];
    let bytes = mpd_bytes(&quads);
    let list = field::panels(&bytes);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].page, 3);
    assert_eq!(list[0].corners[2], (10.0, 20.0));
    assert_eq!(list[0].uv[2], (0.25, 0.5));
}

#[test]
fn panels_ignore_files_that_are_not_panels() {
    assert!(field::panels(b"MBS\0\x01\x02\x03\x04").is_empty());
}

#[test]
fn paint_quad_fills_the_target_with_the_tinted_texel() {
    let page_rgba = vec![
        200u8, 100, 50, 255, 200, 100, 50, 255, 200, 100, 50, 255, 200, 100, 50, 255,
    ];
    let page = Page::new(2, 2, &page_rgba).expect("page");
    let mut raster = Raster::new(4, 4);
    paint_quad(
        &mut raster,
        [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)],
        [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        &page,
        [128, 255, 255, 255],
        [0, 0, 0, 0],
    );
    let center = ((2 * 4 + 2) * 4) as usize;
    assert_eq!(&raster.rgba[center..center + 3], &[100, 100, 50]);
    assert_eq!(raster.rgba[center + 3], 255);
}

#[test]
fn paint_quad_keeps_the_canvas_empty_outside_the_quad() {
    let page_rgba = vec![255u8; 4];
    let page = Page::new(1, 1, &page_rgba).expect("page");
    let mut raster = Raster::new(8, 8);
    paint_quad(
        &mut raster,
        [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)],
        [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        &page,
        [255, 255, 255, 255],
        [0, 0, 0, 0],
    );
    assert_eq!(raster.rgba[0], 255);
    let corner = ((7 * 8 + 7) * 4) as usize;
    assert_eq!(raster.rgba[corner + 3], 0);
}

#[test]
fn paint_quad_mixes_the_fog_colour_by_its_alpha() {
    let page_rgba = vec![255u8, 255, 255, 255];
    let page = Page::new(1, 1, &page_rgba).expect("page");
    let mut raster = Raster::new(4, 4);
    paint_quad(
        &mut raster,
        [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)],
        [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        &page,
        [255, 255, 255, 255],
        [0, 0, 255, 128],
    );
    let center = ((2 * 4 + 2) * 4) as usize;
    assert_eq!(&raster.rgba[center..center + 2], &[127, 127]);
    assert_eq!(raster.rgba[center + 2], 255);
    assert_eq!(raster.rgba[center + 3], 255);
}

#[test]
fn paint_quad_with_a_full_fog_weight_keeps_only_the_fog_colour() {
    let page_rgba = vec![10u8, 20, 30, 255];
    let page = Page::new(1, 1, &page_rgba).expect("page");
    let mut raster = Raster::new(2, 2);
    paint_quad(
        &mut raster,
        [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)],
        [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        &page,
        [255, 255, 255, 255],
        [40, 60, 80, 255],
    );
    let center = ((1 * 2 + 1) * 4) as usize;
    assert_eq!(&raster.rgba[center..center + 3], &[40, 60, 80]);
    assert_eq!(raster.rgba[center + 3], 255);
}
