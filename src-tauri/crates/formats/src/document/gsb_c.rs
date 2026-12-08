//! Decompiles GSB bytecode into C-flavored source, the same deliverable shape
//! as the ASB pseudo view. Every rendering rule below comes from the Ghidra
//! decompilation of `FUN_7100012e34` and its handlers (see
//! `docs/gsb-opcodes.md`); opcodes without decompilation evidence keep the
//! `op_XXXX(..)` fallback with their argument shape only - no invented
//! semantics.

use std::collections::BTreeSet;

use super::gsb::{self, Instr};
use super::rdr;

const CODE_BASE: usize = 0x20;
const MAX_LINES: usize = 5000;

/// C source lines for one script.
pub fn decompile(bytes: &[u8]) -> Vec<String> {
    let mut lines = Vec::new();
    let program = gsb::decode_stream(bytes);
    let (stored, computed) = gsb::crc_status(bytes);

    lines.push(format!(
        "// GSB version {:#04x} / crc {stored:08x} ({})",
        rdr::u32_at(bytes, 0).unwrap_or(0) & 0xff,
        if stored == computed { "ok" } else { "mismatch" },
    ));
    lines.push("// C-flavored rendering of the bytecode. Conventions:".to_string());
    lines.push("// - every write to acc first moves the old value to prev".to_string());
    lines.push(
        "// - reads marked \"simulated 0\" fetch engine state; the value is unknown here"
            .to_string(),
    );
    lines.push(
        "// - fx_XXXX() queues a command to the drama director; the per-op effect lives in the engine".to_string(),
    );
    lines.push(
        "// - op_XXXX() is an opcode without decompilation evidence; only its argument shape is known".to_string(),
    );
    lines.push("void script() {".to_string());

    let targets = jump_targets(bytes, &program.instructions);
    let starts: BTreeSet<usize> = program.instructions.iter().map(|instr| instr.at).collect();
    // A cmp immediately followed by the conditional jump folds into one `if`:
    // cond = pred, and jcc jumps when cond != 1.
    let mut folded_pred: Option<u32> = None;

    for (index, instr) in program.instructions.iter().enumerate() {
        if lines.len() >= MAX_LINES {
            lines.push("    // ... truncated".to_string());
            return lines;
        }
        if targets.contains(&instr.at) {
            lines.push(format!("L{:04x}:", instr.at));
        }

        if instr.op == 0xffff_ffff {
            lines.push("}".to_string());
            return lines;
        }

        if instr.op == 0x8006
            && program
                .instructions
                .get(index + 1)
                .is_some_and(|next| next.op == 0x8003)
        {
            folded_pred = Some(imm(bytes, instr.at, 0));
            continue;
        }
        if let Some(pred) = folded_pred.take() {
            let target = imm(bytes, instr.at, 0) as usize + CODE_BASE;
            lines.push(format!(
                "    if (!({})) goto L{target:04x};",
                pred_text(pred)
            ));
            continue;
        }

        let Some(statement) = statement(bytes, instr, &starts) else {
            continue;
        };
        lines.push(format!("    {statement}"));
    }

    if let Some(error) = &program.error {
        lines.push(format!("    // stream stopped early: {error}"));
    }
    lines.push("}".to_string());
    lines
}

/// The jump targets every `0x8002`/`0x8003` names: `code_base + arg`, the
/// reading confirmed in the decompiled switch and hit 780/780 corpus jumps.
fn jump_targets(bytes: &[u8], instructions: &[Instr]) -> BTreeSet<usize> {
    instructions
        .iter()
        .filter(|instr| matches!(instr.op, 0x8002 | 0x8003))
        .map(|instr| CODE_BASE + imm(bytes, instr.at, 0) as usize)
        .collect()
}

fn pred_text(pred: u32) -> String {
    match pred {
        0x8007 => "acc != 0.0".to_string(),
        0x8008 => "prev == acc".to_string(),
        0x8009 => "prev < acc".to_string(),
        0x800a => "prev <= acc".to_string(),
        0x800b => "acc < prev".to_string(),
        0x800c => "acc <= prev".to_string(),
        other => format!("pred_{other:#06x}"),
    }
}

/// Raw operand word `skip` past the opcode word of the instruction at `at`.
fn imm(bytes: &[u8], at: usize, skip: usize) -> u32 {
    rdr::u32_at(bytes, at + 4 + skip * 4).unwrap_or(0)
}

/// The display arguments after the leading `skip` words (used to drop the
/// leading kind word of the kind-dispatched ops).
fn tail_args(instr: &Instr, skip: usize) -> String {
    instr
        .args
        .iter()
        .skip(skip)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ")
}

fn statement(bytes: &[u8], instr: &Instr, starts: &BTreeSet<usize>) -> Option<String> {
    let at = instr.at;
    let args = instr.args.join(", ");
    match instr.op {
        0x8002 => Some(goto_text(imm(bytes, at, 0), starts)),
        0x8003 => Some(format!(
            "if (!cond) {}",
            goto_text(imm(bytes, at, 0), starts)
        )),

        0x8006 => Some(format!("cond = ({});", pred_text(imm(bytes, at, 0)))),

        0x800d => Some(format!("acc = {};", imm(bytes, at, 0) as i32)),
        0x8011 => Some(format!("acc = {:?}f;", f32::from_bits(imm(bytes, at, 0)))),
        0x8012 => Some("acc = saved;".to_string()),
        0x8014 => Some(format!("saved = {};", imm(bytes, at, 0))),
        0x8015 => Some(format!(
            "var[{}] = {};",
            imm(bytes, at, 0) as i32,
            imm(bytes, at, 1) as i32
        )),

        // Variable store (FUN_7100005650 = system root +0xf8): one u32 array
        // read as float (gvar_f) or int (gvar_i), plus a bit-flag array with
        // key ranges >=1000 and <1000 (offset 968). See docs/gsb-opcodes.md.
        0x800e => Some(format!("acc = gvar_f[{}];", imm(bytes, at, 0))),
        0x800f => Some(format!("acc = gvar_i[{}];", imm(bytes, at, 0))),
        0x8010 => Some(format!("acc = flag[{}];", imm(bytes, at, 0))),
        0x8018 => Some(format!(
            "gvar_f[{}] = {};",
            imm(bytes, at, 0),
            imm(bytes, at, 1)
        )),
        0x8019 => Some(format!(
            "gvar_i[{}] = {};",
            imm(bytes, at, 0),
            imm(bytes, at, 1)
        )),
        0x801a => Some(format!(
            "flag[{}] = {};",
            imm(bytes, at, 0),
            imm(bytes, at, 1) != 0
        )),
        0x8042 => Some(format!(
            "acc = flag[{}]; // init to 0 if unset",
            imm(bytes, at, 0)
        )),

        // Grimoire book page (FUN_71000142bc): id 0 opens the page object,
        // id 1 flips it; then the (key, offset) jump table keyed by saved.
        0x8013 => Some(format!(
            "book_page({args}); // grimoire page call, jump table keyed by saved"
        )),
        0x802b => Some(format!(
            "dispatch_mode({args}); // sub-mode switch, jump table keyed by saved"
        )),

        // Tracked-object list (VM+0x148): register now, run later.
        0x8016 => Some(format!("track_object({args});")),
        0x8017 => Some("run_tracked();".to_string()),

        // Preview slot (double-buffered entity display, FUN_71000daf48).
        0x801b => Some(format!("unit_load({});", imm(bytes, at, 0))),
        0x801c => Some("unit_unload();".to_string()),
        0x801d => Some("unit_show();".to_string()),
        0x801e => Some("unit_hide();".to_string()),

        // Modal layers: open/close then park while the layer runs.
        0x8021 => Some("close_modal_wait();".to_string()),
        0x8025 => Some("close_modal_if_open();".to_string()),
        0x802c | 0x802d => Some(format!(
            "open_modal({}, {});",
            imm(bytes, at, 0),
            imm(bytes, at, 1)
        )),
        0x802e => Some("dismiss_modal();".to_string()),
        0x802f => Some("set_layer_flag();".to_string()),

        // World/battle state (DAT_710040a660 / DAT_710040a670).
        0x8030 => Some(format!("show_units({});", imm(bytes, at, 0))),
        0x8031 => Some(format!("hide_units({});", imm(bytes, at, 0))),
        0x8032 => Some(format!("field_flag({});", imm(bytes, at, 0))),
        0x8033 => Some(format!(
            "scene_setup({args}); // parks until the camera is ready"
        )),
        0x8034 => Some(format!(
            "scene_param({}, {});",
            imm(bytes, at, 0),
            imm(bytes, at, 1)
        )),

        // Clock (FUN_7100014fb4): the GrimGrimoire clock puzzles. Hands store
        // (minute + hour*60) * 45 degrees; the read side (0x8087) divides by 45.
        0x8035 => {
            let kind = imm(bytes, at, 0);
            let rest = tail_args(instr, 1);
            Some(match kind {
                0 | 3 => "clock_start();".to_string(),
                1 | 2 => "clock_stop();".to_string(),
                4 => format!("clock_set_hand_1({rest}); // (hour, minute)"),
                5 => format!("clock_set_hand_2({rest});"),
                other => format!("clock_op_{other}({rest});"),
            })
        }

        // World-map floating text (FUN_71000150e8); the ops differ only in the
        // coordinate system: direct, 8.8 fixed-point pixel, world/32.
        0x8036 => Some(format!("map_label_direct({args});")),
        0x8037 => Some(format!("map_label_pixel({args});")),
        0x8038 => Some(format!("map_label_world({args});")),
        0x8039 => Some(format!(
            "units_apply({args}); // per-unit action on each match"
        )),

        0x803a => Some("start_phase_a(); // parks until it clears".to_string()),
        0x803b => Some("start_phase_b(); // parks until it clears".to_string()),
        0x803c => Some(format!("world_state({});", imm(bytes, at, 0))),
        0x803d => Some("world_transition(); // parks until it completes".to_string()),
        0x803e => Some(format!(
            "world_flag_a({}, {});",
            imm(bytes, at, 0),
            imm(bytes, at, 1)
        )),
        0x803f => Some(format!(
            "world_value({}, {});",
            imm(bytes, at, 0),
            imm(bytes, at, 1)
        )),
        0x8040 => Some(format!(
            "world_flag_b({}, {});",
            imm(bytes, at, 0),
            imm(bytes, at, 1)
        )),
        0x8041 => Some(format!("aux_word({});", imm(bytes, at, 0))),

        // World/entity command set (FUN_71000153ac), dispatched on the kind.
        0x8043 => {
            let kind = imm(bytes, at, 0);
            let rest = tail_args(instr, 1);
            Some(match kind {
                0 => "world_input(true);".to_string(),
                1 => "world_input(false);".to_string(),
                3 => format!("goto_world({rest});"),
                5 => format!("entity_move({rest});"),
                8 => "cleanup_dead();".to_string(),
                9 => format!("wait_world_state({rest});"),
                10 => format!("select_units({rest});"),
                11 => format!("camera_to({rest});"),
                12..=15 => format!("wait_world_bit({kind});"),
                16 => "camera_reset();".to_string(),
                other => format!("world_cmd_{other}({rest});"),
            })
        }
        0x8044 => Some(format!("goto_entity({args});")),
        0x8045 => Some(format!("goto_entity_named({args});")),

        // Drama director (DAT_710040a5e8): cast management, the text file
        // table, dialogue pages, and the park on a drained command queue.
        0x8047 => Some(format!("director_cast({args});")),
        0x8048 => Some(format!("director_pair({args});")),
        0x8049 => Some(format!("director_vec3({args});")),
        0x804a => Some(format!("director_rename({args});")),
        0x804b => Some(format!("director_config({args}); // 3x3 block")),
        0x804d => Some(format!("director_alias({args});")),
        0x8052 => {
            let name = instr.strings.first().map(String::as_str).unwrap_or("");
            Some(if name == "NULL" {
                "director_clear();".to_string()
            } else {
                format!("fx_8052({args}); // queued to the drama director")
            })
        }
        0x805b => Some(format!("text_file({});", quote(instr, 0))),
        0x805c => Some(format!("dialogue({args});")),
        0x805d => Some("wait_queue(); // parks until the director queue drains".to_string()),
        0x805e => Some(format!("director_frame_base({});", imm(bytes, at, 0))),
        0x805f => Some(format!("director_sub({args});")),
        0x8060 => Some("wait_director_sub();".to_string()),
        0x8061 => Some("acc = 1; // stubbed engine read, FUN_7100005df0 returns 1".to_string()),
        0x8063 => Some(format!("discard_int({});", imm(bytes, at, 0))),
        0x8069 => Some(format!("aux_cmd({});", imm(bytes, at, 0))),

        // Plain queued director commands: the effect body is engine-side, so
        // the op number stays in the name.
        op @ (0x804c..=0x8068) => Some(format!(
            "fx_{op:04x}({args}); // queued to the drama director"
        )),

        // UI overlay (DAT_7100409fc8).
        0x806e => Some(format!("ui_create({}); // text overlay", quote(instr, 0))),
        0x806f => Some(format!(
            "ui_entry({}, {}, {});",
            imm(bytes, at, 0),
            imm(bytes, at, 1),
            imm(bytes, at, 2)
        )),
        0x8070 => Some(format!("ui_state({});", imm(bytes, at, 0))),
        op @ (0x8071..=0x807c) => {
            let call = if args.is_empty() {
                format!("ui_cmd_{}();", op - 0x8070)
            } else {
                format!("ui_cmd_{}({args});", op - 0x8070)
            };
            Some(call)
        }
        0x807d => {
            let kind = imm(bytes, at, 0);
            let rest = tail_args(instr, 1);
            Some(format!("scene_config_{kind}({rest});"))
        }

        // Battle view (DAT_710040a670).
        0x8080 => Some(format!(
            "camera_pan({args}); // 8.8 fixed targets, n frames"
        )),
        0x8081 => Some(format!("view_mode({});", imm(bytes, at, 0))),

        // Engine reads: `prev = acc; acc = <engine value>`; unknown here.
        0x8082 => Some("acc = world_float(); // world+0xa8 as float, simulated 0".to_string()),
        0x8083 => Some(format!(
            "acc = count_units({}, {}); // simulated 0",
            imm(bytes, at, 0),
            imm(bytes, at, 1)
        )),
        0x8084 => Some(format!("acc = tally({args}); // count table, simulated 0")),
        0x8085 => Some(format!(
            "acc = unit_exists({}); // simulated 0",
            imm(bytes, at, 0)
        )),
        0x8086 => Some(format!(
            "acc = count_type({}, {}); // simulated 0",
            imm(bytes, at, 0),
            imm(bytes, at, 1)
        )),
        0x8087 => Some("acc = clock_hours(); // clock hand angle / 45, simulated 0".to_string()),
        0x8088 => Some("acc = battle_word(); // battle manager field, simulated 0".to_string()),
        0x8089 => Some("acc = count_flagged(); // units matching a mask, simulated 0".to_string()),
        0x808a => Some(format!("acc = unit_query({args}); // simulated 0")),
        0x808b => Some(format!(
            "acc = selection_is({}, {}); // simulated 0",
            imm(bytes, at, 0),
            imm(bytes, at, 1)
        )),

        0x801f => {
            let count = imm(bytes, at, 0);
            let options: Vec<String> = instr.args.iter().skip(1).cloned().collect();
            Some(format!(
                "select({count}, {}); // R unknown, engine picks options[R % count]",
                options.join(", ")
            ))
        }

        0x8022 => Some(format!("load({}); // busy until loaded", quote(instr, 0))),
        0x8023 => Some(format!("actor({}); // busy until loaded", quote(instr, 0))),
        0x8024 => Some(format!("unload_actor({});", quote(instr, 0))),
        0x8027 => Some("return;".to_string()),
        0x8028 => Some(format!("wait_frames({});", imm(bytes, at, 0))),
        // FUN_71000057f0(0,0,0, 0xff / 0, operand): fade toward opaque / clear.
        0x8029 => Some(format!("fade_out({});", imm(bytes, at, 0))),
        0x802a => Some(format!("fade_in({});", imm(bytes, at, 0))),

        // Verified no-ops: the dispatcher case bodies are empty; 0x8020 and
        // 0x807e/0x807f only swallow their operands.
        op @ (0x8000 | 0x8001 | 0x8004 | 0x8005 | 0x8026) => {
            Some(format!("nop; // {op:#06x} verified empty case"))
        }
        0x8020 => Some("nop; // 0x8020 swallows 4 ints".to_string()),
        op @ (0x807e | 0x807f) => Some(format!("nop; // {op:#06x} swallows 3 ints")),

        0x808c => Some("acc = 1.0;".to_string()),

        op => Some(if args.is_empty() {
            format!("op_{op:04x}();")
        } else {
            format!("op_{op:04x}({args});")
        }),
    }
}

/// The `goto` for a raw jump operand, with a boundary note when the target is
/// not the start of a decoded instruction.
fn goto_text(raw: u32, starts: &BTreeSet<usize>) -> String {
    let target = CODE_BASE + raw as usize;
    if starts.contains(&target) {
        format!("goto L{target:04x};")
    } else {
        format!("goto L{target:04x}; /* not on an instruction boundary */")
    }
}

/// The n-th string argument, already decoded without quotes by `decode`.
fn quote(instr: &Instr, index: usize) -> String {
    match instr.strings.get(index) {
        Some(text) => format!("\"{text}\""),
        None => "\"?\"".to_string(),
    }
}
