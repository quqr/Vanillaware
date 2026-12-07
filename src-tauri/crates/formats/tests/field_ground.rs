use std::path::PathBuf;

use formats::field;

fn corpus() -> Option<PathBuf> {
    let path = std::env::var("CORPUS_UFB")
        .unwrap_or_else(|_| r"F:\Codes\UNICORN OVERLORD\extract\000\FieldBG\Field.ufb".to_string());
    let path = PathBuf::from(path);
    if path.is_file() {
        Some(path)
    } else {
        None
    }
}

#[test]
#[ignore]
fn the_authored_box_is_the_quad_rotated_into_the_world() {
    use std::collections::HashMap;

    let Some(path) = corpus() else {
        eprintln!("no corpus, set CORPUS_UFB");
        return;
    };
    let bytes = std::fs::read(&path).expect("read ufb");
    let layout = field::parse(&bytes).expect("layout");
    let dir = path.parent().expect("directory");

    let mut cache: HashMap<usize, Vec<field::Panel>> = HashMap::new();
    let mut total = 0usize;
    let mut matched = 0usize;
    let mut worst: Vec<(f32, String, usize, usize)> = Vec::new();
    let (mut under, mut over) = (0f32, 0f32);

    for record in &layout.records {
        for layer in &record.layers {
            if layer.pair < 0 || layer.flags & 4 == 0 {
                continue;
            }
            let slot = layer.pair as usize;
            let Some(pair) = layout.pairs.get(slot) else {
                continue;
            };
            let panels = cache.entry(slot).or_insert_with(|| {
                field::read_pair(dir, pair)
                    .map(|(model, _)| field::panels(&model))
                    .unwrap_or_default()
            });
            let Some(panel) = panels.get(layer.panel as usize) else {
                continue;
            };

            let quad = field::quad_corners(layer, panel);
            let mut low = f32::MAX;
            let mut high = f32::MIN;
            for corner in &quad {
                low = low.min(corner.0);
                high = high.max(corner.0);
            }
            let drawn = high - low;
            let authored = (layer.max[0] - layer.min[0]).abs();

            total += 1;
            let drift = drawn - authored;
            if drift > over {
                over = drift;
            }
            if drift < under {
                under = drift;
            }
            let slack = 1.5 + 0.01 * authored;
            if drift.abs() <= slack {
                matched += 1;
            } else if worst.len() < 8 {
                worst.push((
                    drift,
                    pair.model.clone(),
                    layer.panel as usize,
                    layer.roll as usize,
                ));
            }
        }
    }

    let rate = matched as f32 / total as f32;
    eprintln!(
        "{matched}/{total} panel layers keep the authored box width ({rate:.4}), drift {under:+.1}..{over:+.1}"
    );
    for entry in &worst {
        eprintln!(
            "   drift {:+.1} on {} panel {} roll {}",
            entry.0, entry.1, entry.2, entry.3
        );
    }
    assert!(total > 100_000, "the corpus carries {total} panel layers");
    assert!(
        rate > 0.94,
        "the drawn quad must reproduce the authored box width ({rate:.4})"
    );
}

#[test]
#[ignore]
fn every_ground_piece_is_one_atlas_cell_pinned_inside_its_record() {
    let Some(path) = corpus() else {
        eprintln!("no corpus, set CORPUS_UFB");
        return;
    };
    let bytes = std::fs::read(&path).expect("read ufb");
    let layout = field::parse(&bytes).expect("layout");

    let mut records = 0usize;
    let mut blocks = 0usize;
    let mut pieces = 0usize;
    let mut square = 0usize;
    let mut one_cell = 0usize;
    let mut centred = 0usize;
    let mut inside = 0usize;
    let mut on_cell = 0usize;
    let mut closed = 0usize;

    for record in &layout.records {
        if record.groups.is_empty() {
            continue;
        }
        records += 1;
        for block in &record.groups {
            blocks += 1;
            let end = block.at + field::GROUP_HEAD + block.count as usize * field::GROUP_ENTRY;
            let next = record.at + record.size;
            if end <= next {
                closed += 1;
            }
            let quads = field::ground_quads(&bytes, block);
            assert_eq!(quads.len(), block.count as usize);
            for quad in quads {
                pieces += 1;
                let (mut lx, mut ly, mut hx, mut hy) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for corner in &quad.corners {
                    lx = lx.min(corner.0);
                    ly = ly.min(corner.1);
                    hx = hx.max(corner.0);
                    hy = hy.max(corner.1);
                }
                if (hx - lx - field::TERRAIN_CELL).abs() < 1e-3
                    && (hy - ly - field::TERRAIN_CELL).abs() < 1e-3
                {
                    square += 1;
                }
                let (mut u0, mut v0, mut u1, mut v1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for uv in &quad.uv {
                    u0 = u0.min(uv.0);
                    v0 = v0.min(uv.1);
                    u1 = u1.max(uv.0);
                    v1 = v1.max(uv.1);
                }
                if (u1 - u0 - 0.125).abs() < 1e-4
                    && (v1 - v0 - 0.25).abs() < 1e-4
                    && (0.0..=1.0).contains(&u0)
                    && (0.0..=1.0).contains(&v1)
                {
                    one_cell += 1;
                }
                if ((lx + hx) * 0.5).abs() < 1e-3 && ((ly + hy) * 0.5).abs() < 1e-3 {
                    centred += 1;
                }
                if quad.at.0 >= record.min[0]
                    && quad.at.0 <= record.max[0]
                    && quad.at.1 >= record.min[2]
                    && quad.at.1 <= record.max[2]
                {
                    inside += 1;
                }
                let (col, row) = (
                    (quad.at.0 - record.min[0] - field::TERRAIN_CELL * 0.5) / field::TERRAIN_CELL,
                    (quad.at.1 - record.min[2] - field::TERRAIN_CELL * 0.5) / field::TERRAIN_CELL,
                );
                if (col - col.round()).abs() < 0.01 && (row - row.round()).abs() < 0.01 {
                    on_cell += 1;
                }
            }
        }
    }

    eprintln!(
        "{records} records carry {blocks} group blocks and {pieces} placed pieces: {square} are exactly one 128-unit cell, {one_cell} cover exactly one atlas cell, {centred} are centred on their own origin, {inside} sit inside their record, {on_cell} land on a cell centre, {closed} blocks close inside their record"
    );
    assert_eq!(
        pieces, layout.derived.group_entries as usize,
        "every entry is one quad"
    );
    assert!(
        pieces > 190_000,
        "the corpus carries {pieces} placed pieces"
    );
    assert_eq!(
        square, pieces,
        "every placed piece must be one 128-unit cell"
    );
    assert_eq!(
        one_cell, pieces,
        "every placed piece must cover one atlas cell"
    );
    assert!(
        centred as f32 / pieces as f32 > 0.9999,
        "a placed piece is authored about its own origin ({centred}/{pieces})"
    );
    assert_eq!(
        inside, pieces,
        "a piece may not leave the record it belongs to"
    );
    assert_eq!(
        closed, blocks,
        "every group block must close inside its record"
    );
    assert!(
        on_cell * 5 > pieces * 2,
        "about half pin to a cell centre, the rest sit a fraction off ({on_cell}/{pieces})"
    );
}

#[test]
#[ignore]
fn every_ground_piece_carries_one_colour_pair() {
    use std::collections::BTreeSet;

    let Some(path) = corpus() else {
        eprintln!("no corpus, set CORPUS_UFB");
        return;
    };
    let bytes = std::fs::read(&path).expect("read ufb");
    let layout = field::parse(&bytes).expect("layout");

    let mut pieces = 0usize;
    let mut flat = 0usize;
    let mut opaque_tint = 0usize;
    let mut no_fog = 0usize;
    let mut tints: BTreeSet<u32> = BTreeSet::new();
    let mut fogs: BTreeSet<u32> = BTreeSet::new();

    for record in &layout.records {
        for block in &record.groups {
            let count = block.count as usize;
            let colours = block.at + field::GROUP_HEAD + count * field::GROUP_TAIL;
            for (index, quad) in field::ground_quads(&bytes, block).into_iter().enumerate() {
                pieces += 1;
                let at = colours + index * field::GROUP_COLOUR;
                let tint = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
                let fog = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap());
                let mut same = 0;
                for vertex in 1..4 {
                    let copy = at + vertex * 8;
                    if bytes[copy..copy + 8] == bytes[at..at + 8] {
                        same += 1;
                    }
                }
                if same == 3 {
                    flat += 1;
                }
                assert_eq!(quad.tint, tint, "the reader takes the first copy");
                assert_eq!(quad.fog, fog, "the reader takes the second word");
                if tint >> 24 == 0xff {
                    opaque_tint += 1;
                }
                if fog & 0x00ff_ffff == 0x00ff_ffff && fog >> 24 == 0 {
                    no_fog += 1;
                }
                tints.insert(tint);
                fogs.insert(fog);
            }
        }
    }

    eprintln!(
        "{pieces} ground pieces: {flat} write the same colour pair for all four vertices; {opaque_tint} tints are opaque; {no_fog} are the white no-fog marker; {} tints and {} fogs in use",
        tints.len(),
        fogs.len()
    );
    assert!(
        pieces > 190_000,
        "the corpus carries {pieces} placed pieces"
    );
    assert_eq!(
        flat, pieces,
        "a colour pair is flat across the four vertices it is written for"
    );
    assert_eq!(
        opaque_tint, pieces,
        "the tint is an RGBA colour with alpha 255"
    );
    assert!(
        tints.len() <= 8,
        "the tint is a palette, {} values seen",
        tints.len()
    );
    assert!(
        fogs.len() <= 64,
        "the fog is a palette, {} values seen",
        fogs.len()
    );
}
