use formats::content::*;

#[test]
fn drg_lists_databases_and_commands() {
    let mut bytes = vec![0u8; 0x38 + 2 * 0x90];
    bytes[..4].copy_from_slice(b"DRG\0");
    bytes[4..8].copy_from_slice(&2u32.to_le_bytes());
    bytes[8..12].copy_from_slice(&0u32.to_le_bytes());
    bytes[0x38..0x38 + 5].copy_from_slice(b"DEBUG");
    let projection = project(&bytes, "drg").expect("drg must expose a content view");
    assert!(projection.sections[0].columns.contains(&"name".to_string()));
    assert_eq!(projection.sections[0].rows.len(), 2);
}

#[test]
fn vs2_shows_id_blocks_and_bit_coverage() {
    let count = 3usize;
    let mut bytes = vec![0u8; 0x10 + count * 4 + count * 8];
    bytes[0..4].copy_from_slice(&(count as u32).to_le_bytes());
    for index in 0..count {
        let at = 0x10 + index * 4;
        bytes[at..at + 4].copy_from_slice(&(1000u32 + index as u32).to_le_bytes());
    }
    bytes[0x10 + count * 4..0x10 + count * 4 + 8].copy_from_slice(&1u64.to_le_bytes());
    let projection = project(&bytes, "vs2").expect("vs2 must expose a content view");

    assert!(projection.bitmap.is_none(), "the flag matrix is gone");
    let titles: Vec<&str> = projection
        .sections
        .iter()
        .map(|section| section.title.as_str())
        .collect();
    assert_eq!(
        titles,
        [
            "Id blocks (largest first)",
            "Entries (windows decoded)",
            "Facts"
        ]
    );

    let blocks = &projection.sections[0];
    assert_eq!(blocks.rows[0][0], "1000..1002", "one contiguous block");

    let entries = &projection.sections[1];
    assert_eq!(
        entries.rows[0][2], "-",
        "bit 0 is the mode flag, not a window"
    );
    assert_eq!(entries.rows[0][3], "float", "mask bit 0 set = float mode");

    let series = projection.series.expect("bit coverage profile");
    assert_eq!(series.points.len(), 64);
    assert!((series.points[0] - 33.3).abs() < 0.1, "bit 0 set in 1 of 3");
    assert!(series.points[1] == 0.0, "bits 1..63 stay dark");
}

#[test]
fn scb_renders_readable_source() {
    let mut bytes = Vec::new();
    let tokens = ["ROOT", "{", "@PAGE", "(", "TITLE", ")", "{", "}", "}"];
    bytes.extend_from_slice(&(tokens.len() as u32).to_le_bytes());
    for token in tokens {
        let raw = token.as_bytes();
        bytes.extend_from_slice(&((raw.len() + 1) as u32).to_le_bytes());
        bytes.extend_from_slice(raw);
        bytes.push(0);
    }
    let projection = project(&bytes, "scb").expect("scb must expose a content view");
    let lines = projection.text.expect("must be a text view");
    assert!(lines.iter().any(|line| line.contains("@PAGE")));
    assert_eq!(lines.first().map(String::as_str), Some("ROOT {"));
}

fn ucb_bytes(cells: &[(u32, u32, u32)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (x, y, word) in cells {
        bytes.extend_from_slice(&x.to_le_bytes());
        bytes.extend_from_slice(&y.to_le_bytes());
        bytes.extend_from_slice(&word.to_le_bytes());
        bytes.extend_from_slice(&0xff00_0000u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 16]);
    }
    bytes
}

#[test]
fn ucb_draws_the_world_grid_by_area() {
    let cells = [
        (0u32, 0u32, 2u32),
        (1, 0, (7u32 << 22) | 2),
        (0, 1, (3u32 << 22) | 5),
        (1, 1, 0),
    ];
    let projection = project(&ucb_bytes(&cells), "ucb").expect("ucb must expose a content view");
    let color = projection.color.expect("ucb must draw a colour map");
    assert_eq!(color.width, 2);
    assert_eq!(color.height, 2);
    assert_eq!(color.rgba.len(), 16);
    assert!(color.legend.contains("2×2"));

    let grid = &projection.sections[0];
    assert_eq!(grid.rows[0][1], "4");
    assert_eq!(grid.rows[1][1], "2");
    assert_eq!(grid.rows[2][1], "2");

    let areas = projection
        .sections
        .iter()
        .find(|section| section.title.starts_with("Areas"))
        .expect("area table");
    assert_eq!(areas.total, 2);
    let classes = projection
        .sections
        .iter()
        .find(|section| section.title.starts_with("Terrain"))
        .expect("class table");
    assert_eq!(classes.total, 3);
}

#[test]
fn ufb_picks_a_mask_and_lists_resources() {
    let resources = [
        ("FieldBG/AC00_00P.MBS", "FieldBG\\AC00_00P.ftx"),
        ("FieldBG/AC01_00P.MPD", "FieldBG\\AC01_00P.ftx"),
    ];
    let width = 4usize;
    let height = 3usize;
    let mut bytes = vec![0u8; 0x88];
    bytes[0..4].copy_from_slice(b"UCFB");
    bytes[0x40..0x44].copy_from_slice(&0u32.to_le_bytes());
    bytes[0x54..0x58].copy_from_slice(&1u32.to_le_bytes());
    bytes[0x58..0x5c].copy_from_slice(&0u32.to_le_bytes());
    bytes[0x5c..0x60].copy_from_slice(&0u32.to_le_bytes());
    bytes[0x60..0x64].copy_from_slice(&(resources.len() as u32).to_le_bytes());

    let mut mask = vec![0u8; 0x3c];
    mask[0x24..0x28].copy_from_slice(&0i32.to_le_bytes());
    mask[0x28..0x2c].copy_from_slice(&0i32.to_le_bytes());
    mask[0x2c..0x30].copy_from_slice(&((width - 1) as i32).to_le_bytes());
    mask[0x30..0x34].copy_from_slice(&((height - 1) as i32).to_le_bytes());
    for index in 0..width * height {
        let value = if index % 2 == 0 {
            0x6641_0000u32
        } else {
            0x6640_0000
        };
        mask.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend_from_slice(&mask);
    for (left, right) in resources {
        bytes.extend_from_slice(left.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(right.as_bytes());
        bytes.push(0);
    }

    let projection = project(&bytes, "ufb").expect("ufb must expose a content view");
    let color = projection.color.expect("ufb must draw a mask");
    assert_eq!(color.width, width as u32);
    assert_eq!(color.height, height as u32);

    let area = projection
        .sections
        .iter()
        .find(|section| section.title.starts_with("Area masks"))
        .expect("mask table");
    assert_eq!(area.total, 1);
    assert_eq!(area.rows[0][3], "50.0%");

    let listed = projection
        .sections
        .iter()
        .find(|section| section.title == "Resource pairs")
        .expect("resource table");
    assert_eq!(listed.rows.len(), 2);
    assert_eq!(listed.rows[0][0], "FieldBG/AC00_00P.MBS");
}

#[test]
fn otm_leads_with_the_resource_it_builds() {
    let mut bytes = vec![0u8; 0x78 + 16];
    bytes[..4].copy_from_slice(b"OTBM");
    bytes[4..8].copy_from_slice(&16u32.to_le_bytes());
    bytes[8..12].copy_from_slice(&0x78u32.to_le_bytes());
    bytes[0x10..0x1b].copy_from_slice(b"ARMORIA.MBS");
    bytes[0x54..0x56].copy_from_slice(&6u16.to_le_bytes());
    bytes[0x56..0x58].copy_from_slice(&274u16.to_le_bytes());
    bytes[0x78..0x7c].copy_from_slice(&0x1_0000u32.to_le_bytes());

    let projection = project(&bytes, "otm").expect("otm must expose a content view");
    assert!(projection
        .note
        .as_deref()
        .unwrap_or("")
        .contains("ARMORIA.MBS"));
    let header = &projection.sections[0];
    assert!(header.rows.iter().any(|row| row[1] == "OTBM"));
    let params = &projection.sections[1];
    assert_eq!(
        params.columns,
        vec!["offset".to_string(), "u16".to_string()]
    );
    assert!(params.rows.iter().any(|row| row[1] == "274"));
    let payload = projection.sections.last().expect("payload section");
    assert_eq!(payload.columns.len(), 4);
    assert_eq!(payload.rows.len(), 4);
    assert_eq!(payload.rows[0][1], "0x00010000");
}

fn mpd_bytes(panels: &[(u16, [(f32, f32); 4])]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"MPD\0");
    bytes.extend_from_slice(&((panels.len() as u32) * 0xa0).to_le_bytes());
    bytes.extend_from_slice(&0x20u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&(panels.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    for (page, corners) in panels {
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&page.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        for (index, corner) in corners.iter().enumerate() {
            bytes.extend_from_slice(&corner.0.to_le_bytes());
            bytes.extend_from_slice(&corner.1.to_le_bytes());
            bytes.extend_from_slice(&0f32.to_le_bytes());
            bytes.extend_from_slice(&0xffff_ffffu32.to_le_bytes());
            bytes.extend_from_slice(&(index as f32 * 0.25).to_le_bytes());
            bytes.extend_from_slice(&(index as f32 * 0.125).to_le_bytes());
        }
        let mut name = [0u8; 0x38];
        name[..1].copy_from_slice(b"7");
        bytes.extend_from_slice(&name);
    }
    bytes
}

#[test]
fn mpd_draws_the_panels_instead_of_dumping_words() {
    let panels = [
        (
            0u16,
            [
                (-128.0f32, -128.0f32),
                (128.0, -128.0),
                (128.0, 128.0),
                (-128.0, 128.0),
            ],
        ),
        (
            2u16,
            [(128.0, 0.0), (384.0, 0.0), (384.0, 128.0), (128.0, 128.0)],
        ),
    ];
    let bytes = mpd_bytes(&panels);
    let projection = project(&bytes, "mpd").expect("mpd must expose a content view");
    assert!(projection
        .note
        .as_deref()
        .unwrap_or("")
        .contains("2 panels"));
    let layout = projection.color.expect("must draw the panel layout");
    assert!(layout.width >= 3 && layout.height >= 3);
    let pages = projection
        .sections
        .iter()
        .find(|section| section.title == "Pages")
        .expect("pages section");
    assert_eq!(pages.rows.len(), 2);
    let records = projection
        .sections
        .iter()
        .find(|section| section.title == "Panels")
        .expect("panels section");
    assert_eq!(records.columns[1], "page");
    assert_eq!(records.rows.len(), 2);
    assert!(records.rows[1][4].starts_with("(128, 0)"));
}

#[test]
fn fsb_maps_the_chunk_layout() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"HEAD");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&16f32.to_le_bytes());
    bytes.extend_from_slice(b"DATA");
    bytes.extend_from_slice(&24u32.to_le_bytes());
    bytes.extend_from_slice(&[7u8; 16]);

    let projection = project(&bytes, "fsb").expect("fsb must expose a content view");
    let chunks = projection
        .sections
        .iter()
        .find(|section| section.title == "Chunks")
        .expect("chunks section");
    assert_eq!(chunks.rows.len(), 2);
    let layout = projection.color.expect("must draw the file layout");
    assert_eq!(layout.width, 720);
    assert!(layout.legend.contains("HEAD"));
}

#[test]
fn mpd_switches_to_the_atlas_when_every_panel_shares_one_rect() {
    let quad = [
        (-128.0f32, -128.0f32),
        (128.0, -128.0),
        (128.0, 128.0),
        (-128.0, 128.0),
    ];
    let panels: Vec<(u16, [(f32, f32); 4])> =
        (0..8).map(|index| ((index % 2) as u16, quad)).collect();
    let projection = project(&mpd_bytes(&panels), "mpd").expect("mpd view");
    let layout = projection.color.expect("must draw something");
    assert!(
        layout.legend.starts_with("Atlas usage"),
        "one repeated rectangle must fall back to the atlas, got: {}",
        layout.legend
    );
}

fn gsb_bytes() -> Vec<u8> {
    let mut bytes = vec![0u8; 0x20];
    bytes[0..4].copy_from_slice(&0x56u32.to_le_bytes());
    // 0x8022 "A.GSB": opcode word, then the string padded to 8 bytes.
    bytes.extend_from_slice(&0x8022u32.to_le_bytes());
    bytes.extend_from_slice(b"A.GSB\0\0\0");
    // 0x8002 jump, operand counted from the start of the code (0x20).
    bytes.extend_from_slice(&0x8002u32.to_le_bytes());
    bytes.extend_from_slice(&0x14u32.to_le_bytes());
    bytes.extend_from_slice(&0x8027u32.to_le_bytes());
    bytes.extend_from_slice(&0xffff_ffffu32.to_le_bytes());
    bytes
}

#[test]
fn gsb_view_is_the_simulation_log_and_final_state() {
    let projection = project(&gsb_bytes(), "gsb").expect("gsb must expose a content view");
    let titles: Vec<&str> = projection
        .sections
        .iter()
        .map(|section| section.title.as_str())
        .collect();
    assert_eq!(
        titles,
        ["Run", "State"],
        "the C decompilation rides in .text"
    );
    assert!(
        projection
            .text
            .as_ref()
            .is_some_and(|lines| lines.iter().any(|line| line.contains("load(\"A.GSB\")"))),
        "the C decompilation must name the sub-script"
    );

    let run = &projection.sections[0];
    let kinds: Vec<&str> = run.rows.iter().map(|row| row[1].as_str()).collect();
    assert_eq!(
        kinds,
        ["yield", "step", "step", "step"],
        "load, jump, ret, halt"
    );
    assert!(
        run.rows[1][3].contains("jmp"),
        "the jump is logged: {}",
        run.rows[1][3]
    );
    assert!(
        run.rows[1][4].contains("0x34"),
        "target is absolute: {}",
        run.rows[1][4]
    );

    let state = &projection.sections[1];
    let halted = state
        .rows
        .iter()
        .find(|row| row[0] == "halted")
        .expect("state reports halted");
    assert_eq!(halted[1], "true");
    assert!(projection.color.is_none(), "no invented code map");
}

#[test]
fn gsb_marks_a_short_file_instead_of_guessing() {
    let projection = project(&[0u8; 0x10], "gsb").expect("still a view");
    assert!(projection.sections.is_empty());
    assert!(projection.note.unwrap_or_default().contains("0x20"));
}
