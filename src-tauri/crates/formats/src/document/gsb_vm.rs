//! Runnable GSB interpreter, transcribed from `FUN_7100012e34` (GrimGrimoire
//! `main`, base 0x7100000000) and its handlers. Every rule below cites the
//! decompiled function it came from; anything the handler delegates to the
//! game engine is recorded as an effect with the engine value simulated as 0.
//!
//! VM context (`param_1`, a `long*`): `[0x16]` u16 phase (0 init, 1 running,
//! 2 menu wait); `[0x33]` script blob (blob+0x180 = code base); `[0x37]` code
//! base (= file + 0x20); `[0x38]` cursor; `+0x1c8` repeat counter (0x8028);
//! `+0x1cc`/`+0x1d0` prev/acc f32; `+0x1d4` cond flag (0x8006 writes); `+0x1d8`
//! saved register; `+0x1e0` (i32,i32) vars (0x8015); `+0x1f8` flags (bit1 =
//! halted). Full table: docs/gsb-opcodes.md.
//!
//! The frame loop: advance the cursor by one word, switch on the opcode,
//! and either continue, or `return 0` **with the cursor reset to the current
//! instruction** (`LAB_7100013f50`) so the op runs again next frame - that is
//! how the engine waits. This simulation cannot run the engine, so every
//! "busy" answer is treated as finished and recorded as a yield instead.

mod events;

pub use events::Event;

use super::gsb::{self, Instr};

const CODE_BASE: usize = 0x20;

/// Result of running one script to completion (or to the step budget).
#[derive(Debug, Clone)]
pub struct RunTrace {
    pub events: Vec<Event>,
    pub steps: usize,
    pub halted: bool,
    /// None when the program halted cleanly.
    pub stopped: Option<String>,
    pub prev: f32,
    pub acc: f32,
    pub cond: bool,
    pub saved: u32,
    pub vars: Vec<(i32, i32)>,
}

impl RunTrace {
    fn step(&mut self, at: usize, label: &str, note: &str) {
        if self.events.len() < 4000 {
            self.events.push(Event::Step {
                at,
                label: label.to_string(),
                note: note.to_string(),
            });
        }
    }

    fn park(&mut self, at: usize, label: &str, note: &str) {
        if self.events.len() < 4000 {
            self.events.push(Event::Yield {
                at,
                label: label.to_string(),
                note: note.to_string(),
            });
        }
    }

    fn random(&mut self, at: usize, label: &str, note: &str) {
        if self.events.len() < 4000 {
            self.events.push(Event::Nondeterministic {
                at,
                label: label.to_string(),
                note: note.to_string(),
            });
        }
    }
}

/// What the frame loop knows about one opcode.
enum Verdict {
    Continue,
    /// Leave the interpreter loop; the string says why.
    Stop(String),
    /// Jump to an absolute cursor position.
    Goto(usize),
}

fn op_label(instr: &Instr) -> String {
    instr.label()
}

fn note_of(instr: &Instr) -> String {
    instr.args.join(", ")
}

/// Run `bytes` as a script. `max_steps` bounds programs whose waits would
/// normally be paced by the engine.
pub fn run(bytes: &[u8], max_steps: usize) -> RunTrace {
    let mut vm = RunTrace {
        events: Vec::new(),
        steps: 0,
        halted: false,
        stopped: None,
        prev: 0.0,
        acc: 0.0,
        cond: false,
        saved: 0,
        vars: Vec::new(),
    };
    let mut cursor = CODE_BASE;

    while vm.steps < max_steps {
        let Some(op) = super::rdr::u32_at(bytes, cursor) else {
            vm.stopped = Some(format!("cursor {cursor:#x} left the file"));
            break;
        };

        if op == 0xffff_ffff {
            // default branch of the switch: flags |= 2, then park; bit 1 is
            // the "script finished" marker the caller polls.
            vm.halted = true;
            vm.step(cursor, "halt", "");
            break;
        }

        let decoded = gsb::decode(bytes, cursor);
        let instr = match decoded {
            Some(instr) => instr,
            None => {
                // The engine's `default:` branch advances one word and does
                // nothing else, so an unknown opcode is a 4-byte no-op.
                if vm.events.len() < 4000 {
                    vm.events.push(Event::Unknown { at: cursor, op });
                }
                vm.steps += 1;
                cursor += 4;
                continue;
            }
        };
        let label = op_label(&instr);
        let at = cursor;
        vm.steps += 1;

        let verdict = match op {
            // FUN_7100012e34 groups these five opcodes into one case whose
            // body is empty: the cursor advances, nothing else happens.
            0x8000 | 0x8001 | 0x8004 | 0x8005 | 0x8026 => Verdict::Continue,

            0x8002 => {
                // cursor = code_base + arg (FUN_7100012e34 case 0x8002).
                let target = jump_target(bytes, at);
                match target {
                    Some(to) => {
                        vm.step(at, &label, &format!("-> {to:#x}"));
                        Verdict::Goto(to)
                    }
                    None => Verdict::Stop(format!("jump out of range at {at:#x}")),
                }
            }

            0x8003 => {
                let target = jump_target(bytes, at);
                match target {
                    Some(to) if !vm.cond => {
                        vm.step(at, &label, &format!("taken -> {to:#x}"));
                        Verdict::Goto(to)
                    }
                    Some(to) => {
                        vm.step(at, &label, &format!("skipped (cond true), else {to:#x}"));
                        Verdict::Continue
                    }
                    None => Verdict::Stop(format!("jump out of range at {at:#x}")),
                }
            }

            0x8006 => {
                let pred = super::rdr::u32_at(bytes, at + 4).unwrap_or(0);
                vm.cond = compare(vm.prev, vm.acc, pred);
                let note = format!(
                    "pred {pred:#06x} prev={:.4} acc={:.4} -> {}",
                    vm.prev, vm.acc, vm.cond
                );
                vm.step(at, &label, &note);
                Verdict::Continue
            }

            0x800d => {
                swap(&mut vm.prev, &mut vm.acc);
                vm.acc = imm(bytes, at) as i32 as f32;
                Verdict::Continue
            }
            0x8011 => {
                swap(&mut vm.prev, &mut vm.acc);
                vm.acc = f32::from_bits(imm(bytes, at));
                Verdict::Continue
            }
            0x8012 => {
                swap(&mut vm.prev, &mut vm.acc);
                vm.acc = vm.saved as i32 as f32;
                Verdict::Continue
            }
            0x8014 => {
                vm.saved = imm(bytes, at);
                Verdict::Continue
            }
            0x8015 => {
                // FUN_7100014748: variables are (key, value) pairs; the value
                // is replaced when the key exists.
                let key = imm(bytes, at) as i32;
                let value = imm(bytes, at + 4) as i32;
                match vm.vars.iter_mut().find(|(k, _)| *k == key) {
                    Some(slot) => slot.1 = value,
                    None => vm.vars.push((key, value)),
                }
                vm.step(at, &label, &format!("var[{key}] = {value}"));
                Verdict::Continue
            }

            0x8028 => {
                // Repeat gate: while counter != arg, counter += 1 and park
                // (LAB_7100013f50). The simulation cannot pace frames, so the
                // whole wait collapses into one simulated step.
                let want = imm(bytes, at);
                vm.park(at, &label, &format!("waited {want} frames (simulated)"));
                Verdict::Continue
            }

            0x8027 => {
                // FUN_7100014234: release the blob, pop the caller. This
                // simulation has no call stack, so the return just continues.
                vm.step(at, &label, "return to caller");
                Verdict::Continue
            }

            0x801f => {
                // select: arg1 is the count, args 2..6 the options; the engine
                // calls FUN_7100006620(options[R % count]) with R unknown.
                let count = imm(bytes, at) as usize;
                let options: Vec<String> = instr.args.iter().skip(1).cloned().collect();
                vm.random(
                    at,
                    &label,
                    &format!("count {count} of [{}]", options.join(", ")),
                );
                Verdict::Continue
            }

            0x8022 | 0x8023 => {
                // FUN_7100014940 / FUN_7100014a3c: load the named script or
                // declare the named actor; busy while the loader works.
                vm.park(at, &label, &instr.args.join(", "));
                Verdict::Continue
            }

            0x8029 | 0x802a => {
                vm.step(
                    at,
                    &label,
                    if op == 0x8029 { "fade out" } else { "fade in" },
                );
                Verdict::Continue
            }

            // Ops the engine parks on until a subsystem finishes (all return 0
            // through LAB_7100013f50 while their object is still busy).
            0x8021 | 0x8025 | 0x802c | 0x802d | 0x802e => {
                vm.park(at, &label, "wait for modal layer");
                Verdict::Continue
            }
            0x803a | 0x803b => {
                vm.park(at, &label, "wait for phase object");
                Verdict::Continue
            }
            0x8043 => {
                // FUN_71000153ac: kinds 9 and 12..15 wait for world state and
                // park; the other kinds continue once their init has run.
                let kind = imm(bytes, at);
                let note = if matches!(kind, 9 | 12..=15) {
                    "kind waits for world state".to_string()
                } else {
                    note_of(&instr)
                };
                vm.park(at, &label, &note);
                Verdict::Continue
            }
            0x805d | 0x8060 => {
                vm.park(at, &label, "wait for queue drain");
                Verdict::Continue
            }
            0x8061 => {
                // Stubbed engine read: FUN_7100005df0 returns 1 unconditionally.
                swap(&mut vm.prev, &mut vm.acc);
                vm.acc = 1.0;
                Verdict::Continue
            }

            0x8046..=0x806d => {
                // FUN_710001dd4c: register a named effect with the engine
                // (FUN_710001eee4 / FUN_710001b048). Always continues.
                vm.step(at, &label, &note_of(&instr));
                Verdict::Continue
            }
            0x806e => {
                vm.step(at, &label, "set UI string");
                Verdict::Continue
            }
            0x806f..=0x807c => {
                vm.step(at, &label, "UI command");
                Verdict::Continue
            }

            0x8080 => {
                let note = format!(
                    "camera pan {}, {} over {} frames",
                    imm(bytes, at),
                    imm(bytes, at + 4),
                    imm(bytes, at + 8)
                );
                vm.step(at, &label, &note);
                Verdict::Continue
            }

            0x808c => {
                swap(&mut vm.prev, &mut vm.acc);
                vm.acc = 1.0;
                Verdict::Continue
            }

            0x800e | 0x800f | 0x8010 | 0x8082 | 0x8083 | 0x8084 | 0x8085 | 0x8086 | 0x8087
            | 0x8088 | 0x8089 | 0x808b => {
                // Reads of engine state (variables, flags, unit counts, the
                // camera angle). The value is unknown to the simulation.
                swap(&mut vm.prev, &mut vm.acc);
                vm.acc = 0.0;
                let note = format!(
                    "acc <- engine value (simulated 0), args {}",
                    note_of(&instr)
                );
                vm.random(at, &label, &note);
                Verdict::Continue
            }

            _ => {
                // Every remaining handler either pokes the engine directly or
                // registers something with it; the decompiled ones return
                // "continue" once their init side has run.
                vm.step(at, &label, &note_of(&instr));
                Verdict::Continue
            }
        };

        match verdict {
            Verdict::Continue => cursor = next(bytes, at),
            Verdict::Goto(to) => cursor = to,
            Verdict::Stop(reason) => {
                vm.stopped = Some(reason);
                break;
            }
        }
    }

    if vm.stopped.is_none() && !vm.halted && vm.steps >= max_steps {
        vm.stopped = Some(format!("step budget {max_steps} exhausted"));
    }
    vm
}

fn swap(prev: &mut f32, acc: &mut f32) {
    std::mem::swap(prev, acc);
}

/// First argument word of the instruction at `at`.
fn imm(bytes: &[u8], at: usize) -> u32 {
    super::rdr::u32_at(bytes, at + 4).unwrap_or(0)
}

/// Jump operand: the engine computes `code_base + arg` and the code base is
/// the loaded file at +0x20, so targets are `arg + 0x20` - the reading that
/// lands 780/780 corpus jumps on instruction boundaries. A target on the halt
/// word (the stream terminator) is also accepted.
fn jump_target(bytes: &[u8], at: usize) -> Option<usize> {
    let raw = imm(bytes, at) as usize;
    let target = CODE_BASE + raw;
    let valid = target < bytes.len()
        && (gsb::width(bytes, target).is_some()
            || super::rdr::u32_at(bytes, target) == Some(0xffff_ffff));
    valid.then_some(target)
}

/// Cursor after the instruction at `at`; the engine falls back to a 4-byte
/// advance for opcodes it does not know.
fn next(bytes: &[u8], at: usize) -> usize {
    gsb::width(bytes, at).map(|len| at + len).unwrap_or(at + 4)
}

fn compare(prev: f32, acc: f32, pred: u32) -> bool {
    match pred {
        0x8007 => acc != 0.0,
        0x8008 => prev == acc,
        0x8009 => prev < acc,
        0x800a => prev <= acc,
        0x800b => acc < prev,
        0x800c => acc <= prev,
        _ => false,
    }
}
