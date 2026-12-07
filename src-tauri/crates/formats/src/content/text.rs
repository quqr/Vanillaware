use super::base::{Projection, Section};
use crate::document::rdr;

/// OTM is a 0x78 byte header plus a payload: `magic "OTBM"`, `+0x04` payload
/// size, `+0x08` header size (always 0x78), a 64 byte resource name at `+0x10`
/// and a handful of `u16` fields at `+0x54`. The name points at the `.mbs` or
/// `.fsb` the object is built from, so the projection leads with it.
pub(crate) fn otm(bytes: &[u8]) -> Projection {
    let size = bytes.len();
    let payload = rdr::u32_at(bytes, 4).unwrap_or(0) as usize;
    let header = rdr::u32_at(bytes, 8).unwrap_or(0) as usize;

    let name_bytes = bytes.get(0x10..0x50).unwrap_or(&[]);
    let end = name_bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(name_bytes.len());
    let name = String::from_utf8_lossy(&name_bytes[..end])
        .trim()
        .to_string();

    let mut out = Projection::new("OTM object template");
    out.note = Some(format!(
        "{} / header {header:#x} / payload {payload} B / file {size} B",
        if name.is_empty() { "unnamed" } else { &name }
    ));

    let mut head = Vec::new();
    for offset in [0x00usize, 0x04, 0x08, 0x0c] {
        let value = rdr::u32_at(bytes, offset).unwrap_or(0);
        head.push(vec![
            format!("+{offset:#04x}"),
            format!("0x{value:08x}"),
            value.to_string(),
        ]);
    }
    let magic = bytes
        .get(..4)
        .map(|raw| String::from_utf8_lossy(raw).to_string())
        .unwrap_or_default();
    head.push(vec!["magic".to_string(), magic, String::new()]);
    out.sections
        .push(Section::new("Header", &["offset", "value", "dec"], head, 5));

    let params: Vec<Vec<String>> = (0..(0x78usize.saturating_sub(0x54)) / 2)
        .map(|index| {
            let at = 0x54 + index * 2;
            let value = rdr::u16_at(bytes, at).unwrap_or(0);
            vec![format!("+{at:#04x}"), value.to_string()]
        })
        .collect();
    let total = params.len() as u64;
    out.sections.push(Section::new(
        "Parameters",
        &["offset", "u16"],
        params,
        total,
    ));

    let start = header.max(0x78);
    let body = bytes.get(start..).unwrap_or(&[]);
    let words = body.len() / 4;
    let rows: Vec<Vec<String>> = (0..words)
        .map(|index| {
            let value = rdr::u32_at(body, index * 4).unwrap_or(0);
            let float = rdr::f32_at(body, index * 4).unwrap_or(0.0);
            vec![
                index.to_string(),
                format!("0x{value:08x}"),
                value.to_string(),
                if float.is_finite() {
                    format!("{float:.3}")
                } else {
                    "-".to_string()
                },
            ]
        })
        .collect();
    let total = rows.len() as u64;
    out.sections.push(Section::new(
        "Payload",
        &["#", "hex", "u32", "f32"],
        rows,
        total,
    ));
    out
}

/// GSB is the bytecode GrimGrimoire runs its drama scenes with: a 0x20 byte
/// header, then `[u32 opcode][args]` with strings inline. The view is the
/// decompilation: C-flavored source (`document/gsb_c`, the ASB pseudo shape)
/// followed by the transcribed simulation - run log and final machine state.
pub(crate) fn gsb(bytes: &[u8]) -> Projection {
    let mut out = Projection::new("GSB script");
    if bytes.len() < 0x20 {
        out.note = Some("shorter than the 0x20 byte header".into());
        return out;
    }

    let (stored, computed) = crate::document::gsb::crc_status(bytes);
    out.note = Some(format!(
        "GrimGrimoire drama bytecode / version {:#04x} / crc {stored:08x} ({}) / C decompilation above, run log below",
        rdr::u32_at(bytes, 0).unwrap_or(0) & 0xff,
        if stored == computed { "ok" } else { "mismatch" },
    ));

    out.text = Some(crate::document::gsb_c::decompile(bytes));

    // Simulation: the same interpreter semantics transcribed from
    // FUN_7100012e34, run with engine values simulated as 0. Shows how far a
    // deterministic read of the script gets and where it needs the engine.
    let trace = crate::document::gsb_vm::run(bytes, 20_000);
    let mut run_rows: Vec<Vec<String>> = trace
        .events
        .iter()
        .enumerate()
        .map(|(index, event)| {
            vec![
                index.to_string(),
                event.kind().to_string(),
                format!("{:#06x}", event.at()),
                event.label(),
                event.note(),
            ]
        })
        .collect();
    let run_total = run_rows.len() as u64;
    run_rows.truncate(300);
    out.sections.push(Section::new(
        "Run",
        &["#", "kind", "at", "op", "note"],
        run_rows,
        run_total,
    ));

    let mut state = vec![
        vec!["steps".to_string(), trace.steps.to_string()],
        vec!["halted".to_string(), trace.halted.to_string()],
        vec![
            "stopped".to_string(),
            trace.stopped.clone().unwrap_or_else(|| "-".into()),
        ],
        vec!["prev".to_string(), format!("{:.4}", trace.prev)],
        vec!["acc".to_string(), format!("{:.4}", trace.acc)],
        vec!["cond".to_string(), trace.cond.to_string()],
        vec!["saved".to_string(), trace.saved.to_string()],
    ];
    for (key, value) in &trace.vars {
        state.push(vec![format!("var[{key}]"), value.to_string()]);
    }
    let state_total = state.len() as u64;
    out.sections.push(Section::new(
        "State",
        &["field", "value"],
        state,
        state_total,
    ));

    out
}

/// BIN is a bare data table: BookList / ShotList / GalleryList / MissionList /
/// NoteList / SubtitleList / BranchParam / DramaText. Every one is a run of
/// fixed-stride records whose stride differs per table and is owned by the
/// loader, so show the raw words with an ASCII column instead of inventing
/// fields. Names show up readable in the ASCII column, which is what makes
/// these tables inspectable at all.
pub(crate) fn bin(bytes: &[u8]) -> Projection {
    let mut out = Projection::new("BIN data table");
    let words = bytes.len() / 4;
    out.note = Some(format!(
        "{} bytes / {words} words{}",
        bytes.len(),
        if bytes.len() % 4 == 0 {
            String::new()
        } else {
            format!(" ({} trailing bytes)", bytes.len() % 4)
        }
    ));
    let rows: Vec<Vec<String>> = (0..words.min(2000))
        .map(|index| {
            let at = index * 4;
            let word = rdr::u32_at(bytes, at).unwrap_or(0);
            let float = rdr::f32_at(bytes, at).unwrap_or(0.0);
            let ascii: String = bytes[at..at + 4]
                .iter()
                .map(|&byte| {
                    if (0x20..0x7f).contains(&byte) {
                        byte as char
                    } else {
                        '.'
                    }
                })
                .collect();
            vec![
                format!("{at:#06x}"),
                format!("{word:#010x}"),
                word.to_string(),
                if float.is_finite() && float.abs() > 1e-9 && float.abs() < 1e9 {
                    format!("{float:.4}")
                } else {
                    "-".into()
                },
                ascii,
            ]
        })
        .collect();
    let total = words as u64;
    out.sections.push(Section::new(
        "Words",
        &["at", "hex", "u32", "f32", "ascii"],
        rows,
        total,
    ));
    out
}

pub(crate) fn orb(bytes: &[u8]) -> Projection {
    use crate::document::orb;
    let cameras = orb::cameras(bytes);
    let resources = orb::resources(bytes);
    let mut out = Projection::new("ORB round cameras");
    out.note = Some(format!(
        "{} cameras / {} resource paths",
        cameras.len(),
        resources.len()
    ));

    if !cameras.is_empty() {
        let rows: Vec<Vec<String>> = cameras
            .iter()
            .enumerate()
            .map(|(index, camera)| {
                vec![
                    index.to_string(),
                    camera.stage.clone(),
                    camera.label.clone(),
                    format!("{:.1}", camera.position[0]),
                    format!("{:.1}", camera.position[1]),
                    format!("{:.1}", camera.position[2]),
                ]
            })
            .collect();
        let total = rows.len() as u64;
        out.sections.push(Section::new(
            "Cameras",
            &["#", "stage", "index", "X", "Y", "Z"],
            rows,
            total,
        ));
    }

    if !resources.is_empty() {
        let rows: Vec<Vec<String>> = resources
            .iter()
            .enumerate()
            .map(|(index, path)| {
                let short = path
                    .rsplit_once("Data\\")
                    .map(|(_, rest)| rest.to_string())
                    .unwrap_or_else(|| path.clone());
                vec![index.to_string(), short, path.clone()]
            })
            .collect();
        let total = rows.len() as u64;
        out.sections.push(Section::new(
            "Resources",
            &["#", "relative path", "raw path"],
            rows,
            total,
        ));
    }

    out
}
