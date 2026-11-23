//! ```text
//! ```

use super::arena::{Builder, DocArena, DocMark};
use super::awb;
use super::utf;

pub fn build(bytes: &[u8], title: &str) -> DocArena {
    let mut builder = Builder::new();
    let root = builder.root(title);
    builder.field(root, "size", bytes.len().to_string());

    let tables = utf::append(&mut builder, root, bytes);

    let bank_at = find(bytes, b"AFS2");
    match bank_at {
        Some(at) => {
            let group = builder.group(root, Some("audioBank"), "Audio Bank (AFS2)");
            builder.field(group, "offset", format!("0x{at:x}"));
            match awb::parse(bytes, at) {
                Some(bank) => {
                    builder.field(group, "entries", bank.entries.len().to_string());
                    builder.field(group, "bytes", bank.declared_total.to_string());
                    builder.field(
                        group,
                        "dataStart",
                        format!("0x{:x}", bank.data_start.saturating_sub(at)),
                    );
                    let end = at + bank.declared_total as usize;
                    builder.field(group, "end", format!("0x{end:x}"));
                    builder.field(
                        group,
                        "payload",
                        if bank.streamed {
                            format!(
                                "streamed: {} of {} bytes are in this file",
                                bytes.len().saturating_sub(at),
                                bank.declared_total
                            )
                        } else {
                            format!("inline: {} bytes", bank.declared_total)
                        },
                    );
                    builder.field(
                        group,
                        "trailing",
                        bytes.len().saturating_sub(end).to_string(),
                    );
                    builder.check(
                        "acb.bank",
                        "AFS2 starts after the table area",
                        bank_at.unwrap_or(0) > 0,
                        Some(format!("@{at:#x}")),
                    );
                    let tiled = bank.entries.last().is_some_and(|entry| {
                        entry.offset + entry.size == bank.declared_total as usize
                    });
                    builder.check(
                        "acb.bankClosed",
                        "the AFS2 descriptor closes inside the file and its entries tile the declared total",
                        bank.data_start + 4 <= bytes.len() && tiled,
                        Some(if bank.streamed {
                            format!("streamed, {end:#x} > {:#x}", bytes.len())
                        } else {
                            format!("{end:#x} / {:#x}", bytes.len())
                        }),
                    );
                }
                None => {
                    builder.warn(format!("AFS2 @0x{at:x} header does not close"));
                    builder.mark(group, DocMark::Warn);
                }
            }
        }
        None => {
            builder.field(root, "audioBank", "- (pure cue sheet)");
        }
    }

    builder.check(
        "acb.tables",
        "at least one @UTF table",
        tables > 0,
        Some(format!("{tables} tables")),
    );

    builder.finish()
}

fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    if bytes.len() < needle.len() {
        return None;
    }
    bytes
        .windows(needle.len())
        .position(|window| window == needle)
}
