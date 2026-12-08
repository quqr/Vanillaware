use super::base::{Projection, Section, Series};
use crate::document::rdr;

/// VoiceSpeak.vs2 is the voice-line gate table: `u32 count`, then `count`
/// ascending u32 voice ids, then `count` u64 masks. The decompiled consumer
/// (`FUN_71002f9b88`, program 13main) reads each mask as: bit0 = mode flag
/// (0: integer step = progress/100, 1: float step = progress/total x 62),
/// bits 1..63 = 63 progress windows; the voice plays only while the current
/// step's bit is set. The view shows the id blocks, the window decode per
/// entry, and the per-bit coverage profile.
pub(crate) fn vs2(bytes: &[u8]) -> Projection {
    let count = rdr::u32_at(bytes, 0).unwrap_or(0) as usize;
    let mut out = Projection::new("VoiceSpeak voice gate");
    let ids_at = 0x10;
    let mask_at = ids_at + count * 4;
    let expected = mask_at + count * 8;
    if expected != bytes.len() {
        out.note = Some(format!(
            "{count} entries but 16 + {count}×4 + {count}×8 = {expected} (file {})",
            bytes.len()
        ));
        return out;
    }

    let ids: Vec<u32> = (0..count)
        .map(|index| rdr::u32_at(bytes, ids_at + index * 4).unwrap_or(0))
        .collect();

    // Contiguous id runs: the id space is allocated in blocks, and the block
    // starts are the file's real structure.
    let mut runs: Vec<(u32, u32, usize)> = Vec::new();
    let mut run_start = 0usize;
    for index in 1..=count {
        let broken = index == count || ids[index] != ids[index - 1] + 1;
        if broken {
            runs.push((ids[run_start], ids[index - 1], index - run_start));
            run_start = index;
        }
    }

    out.note = Some(format!(
        "{count} voice ids (ascending) -> one u64 window mask each, {} contiguous id blocks. \
         The mask (FUN_71002f9b88): bit0 = mode flag (0: integer progress/100, 1: float \
         progress/total x 62); bits 1..63 = 63 progress windows, and the voice plays only \
         while the current step's bit is set.",
        runs.len(),
    ));

    let mut ordered = runs.clone();
    ordered.sort_by_key(|(start, end, _)| std::cmp::Reverse(end - start));
    let rows: Vec<Vec<String>> = ordered
        .iter()
        .take(60)
        .map(|(start, end, size)| {
            vec![
                format!("{start}..{end}"),
                size.to_string(),
                format!("{:.1}%", 100.0 * *size as f64 / count.max(1) as f64),
            ]
        })
        .collect();
    out.sections.push(Section::new(
        "Id blocks (largest first)",
        &["voice id range", "entries", "share"],
        rows,
        runs.len() as u64,
    ));

    // Per-bit coverage: how many entries set each bit. Bit 0 counts mode
    // flags, bits 1..63 count playable windows.
    let mut coverage = vec![0u64; 64];
    let mut zero_masks = 0u64;
    let mut float_mode = 0u64;
    let mut window_rows: Vec<Vec<String>> = Vec::new();
    for index in 0..count {
        let mask = rdr::u64_at(bytes, mask_at + index * 8).unwrap_or(0);
        if mask == 0 {
            zero_masks += 1;
        } else {
            if mask & 1 == 1 {
                float_mode += 1;
            }
            for bit in 0..64 {
                if mask >> bit & 1 == 1 {
                    coverage[bit] += 1;
                }
            }
        }
        if index < 200 {
            window_rows.push(vec![
                index.to_string(),
                ids[index].to_string(),
                windows_text(mask),
                if mask != 0 && mask & 1 == 1 {
                    "float"
                } else {
                    "int"
                }
                .to_string(),
            ]);
        }
    }
    let share: Vec<f32> = coverage
        .iter()
        .map(|hits| (100.0 * *hits as f64 / count.max(1) as f64) as f32)
        .collect();
    out.series = Some(Series {
        label: "% of entries with the bit set".to_string(),
        points: share,
        note: Some("x = mask bit 0..63. Bit 0 is the mode flag; bits 1..63 are the 63 progress windows, and the decay toward bit 63 is voices whose playable window ends early".to_string()),
    });

    out.sections.push(Section::new(
        "Entries (windows decoded)",
        &["#", "voice id", "progress windows", "mode"],
        window_rows,
        count as u64,
    ));

    let facts = vec![
        vec![
            "layout".to_string(),
            "16 + count*4 (ids) + count*8 (masks), no magic".to_string(),
        ],
        vec!["entries".to_string(), count.to_string()],
        vec![
            "id range".to_string(),
            format!(
                "{} .. {} in {} blocks",
                ids.first().copied().unwrap_or(0),
                ids.last().copied().unwrap_or(0),
                runs.len()
            ),
        ],
        vec![
            "verdict (FUN_71002f9b88)".to_string(),
            "step = progress/100 (bit0=0) or progress/total x 62 (bit0=1); voice plays while bit(step+1) is set".to_string(),
        ],
        vec![
            "float-mode entries".to_string(),
            format!("{float_mode}"),
        ],
        vec![
            "zero masks".to_string(),
            format!("{zero_masks} entries set no bit (never speak)"),
        ],
    ];
    out.sections
        .push(Section::new("Facts", &["item", "value"], facts, 6));

    out
}

/// Decode a mask into progress-window ranges like "1-6, 13-19, 30". Bit n
/// (n >= 1) covers progress step n-1; bit 0 is the mode flag, not a window.
fn windows_text(mask: u64) -> String {
    if mask == 0 {
        return "-".to_string();
    }
    let mut parts: Vec<String> = Vec::new();
    let mut run: Option<(u32, u32)> = None;
    for bit in 1..64u32 {
        if mask >> bit & 1 == 1 {
            run = Some(match run {
                Some((start, _)) => (start, bit - 1),
                None => (bit - 1, bit - 1),
            });
        } else if let Some((start, end)) = run.take() {
            parts.push(if start == end {
                start.to_string()
            } else {
                format!("{start}-{end}")
            });
        }
    }
    if let Some((start, end)) = run {
        parts.push(if start == end {
            start.to_string()
        } else {
            format!("{start}-{end}")
        });
    }
    if parts.is_empty() {
        "-".to_string()
    } else {
        parts.join(", ")
    }
}
