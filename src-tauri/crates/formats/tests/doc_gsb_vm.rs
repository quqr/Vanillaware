//! Tests for the runnable GSB interpreter (`gsb_vm`), transcribed from
//! `FUN_7100012e34`. Each program is hand-assembled with the documented
//! instruction widths.

use formats::document::gsb_vm::{self, Event};

fn header() -> Vec<u8> {
    let mut bytes = vec![0u8; 0x20];
    bytes[0..4].copy_from_slice(&0x56u32.to_le_bytes());
    bytes
}

fn word(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

#[test]
fn a_true_comparison_falls_through_the_conditional_jump() {
    // setvar[1]=42; acc=5; acc=7; cmp(prev<acc) -> true; jcc skipped; halt.
    let mut bytes = header();
    word(&mut bytes, 0x8015);
    word(&mut bytes, 1);
    word(&mut bytes, 42);
    word(&mut bytes, 0x800d);
    word(&mut bytes, 5);
    word(&mut bytes, 0x800d);
    word(&mut bytes, 7);
    word(&mut bytes, 0x8006);
    word(&mut bytes, 0x8009);
    word(&mut bytes, 0x8003);
    let skip_target = bytes.len() as u32 + 4 - 0x20;
    word(&mut bytes, skip_target);
    word(&mut bytes, 0xffff_ffff);

    let trace = gsb_vm::run(&bytes, 100);

    assert!(trace.halted, "stopped: {:?}", trace.stopped);
    assert_eq!(
        trace.steps, 5,
        "setvar, two loads, cmp, jcc; the halt is free"
    );
    assert_eq!(trace.prev, 5.0);
    assert_eq!(trace.acc, 7.0);
    assert!(trace.cond);
    assert_eq!(trace.vars, vec![(1, 42)]);

    let notes: Vec<String> = trace.events.iter().map(|event| event.note()).collect();
    assert!(notes.iter().any(|note| note.contains("var[1] = 42")));
    assert!(trace
        .events
        .iter()
        .any(|event| event.label().contains("cmp")));
    let jcc_note = trace
        .events
        .iter()
        .find(|event| event.label().contains("jcc"))
        .map(|event| event.note())
        .expect("jcc is logged");
    assert!(
        jcc_note.contains("skipped"),
        "cond true must not jump: {jcc_note}"
    );
}

#[test]
fn a_false_comparison_takes_the_conditional_jump() {
    // Same program shape, but pred is acc<prev (0x800b): 7<5 is false, so the
    // jcc must land on its target.
    let mut bytes = header();
    word(&mut bytes, 0x800d);
    word(&mut bytes, 5);
    word(&mut bytes, 0x800d);
    word(&mut bytes, 7);
    word(&mut bytes, 0x8006);
    word(&mut bytes, 0x800b);
    word(&mut bytes, 0x8003);
    let jump_target = bytes.len() as u32 + 8 - 0x20; // skips one op, lands on halt
    word(&mut bytes, jump_target);
    word(&mut bytes, 0x808c); // acc = 1.0, must be jumped over
    word(&mut bytes, 0xffff_ffff);

    let trace = gsb_vm::run(&bytes, 100);

    assert!(trace.halted, "stopped: {:?}", trace.stopped);
    assert!(!trace.cond, "7<5 is false");
    // The 0x808c after the jump never ran, so acc stays 7.
    assert_eq!(trace.acc, 7.0);
    let taken = trace
        .events
        .iter()
        .find(|event| event.label().contains("jcc"))
        .map(|event| event.note())
        .expect("jcc is logged");
    assert!(taken.contains("taken"), "cond false must jump: {taken}");
}

#[test]
fn an_unknown_opcode_is_a_four_byte_no_op() {
    let mut bytes = header();
    word(&mut bytes, 0x8999);
    word(&mut bytes, 0xffff_ffff);

    let trace = gsb_vm::run(&bytes, 100);

    assert!(trace.halted, "stopped: {:?}", trace.stopped);
    assert_eq!(trace.steps, 1, "the unknown op counts, the halt is free");
    assert!(matches!(trace.events[0], Event::Unknown { op: 0x8999, .. }));
}

#[test]
fn a_wait_parks_once_and_a_load_yields() {
    let mut bytes = header();
    word(&mut bytes, 0x8022);
    bytes.extend_from_slice(b"B.GSB\0\0\0");
    word(&mut bytes, 0x8028);
    word(&mut bytes, 30);
    word(&mut bytes, 0xffff_ffff);

    let trace = gsb_vm::run(&bytes, 100);

    assert!(trace.halted, "stopped: {:?}", trace.stopped);
    let kinds: Vec<&str> = trace.events.iter().map(|event| event.kind()).collect();
    assert_eq!(
        kinds,
        ["yield", "yield", "step"],
        "the loader is busy, the wait collapses to one simulated frame"
    );
    assert!(trace.events[1].note().contains("30"));
}

#[test]
fn an_out_of_range_jump_stops_instead_of_panicking() {
    let mut bytes = header();
    word(&mut bytes, 0x8002);
    word(&mut bytes, 0x7fff_ffff);

    let trace = gsb_vm::run(&bytes, 100);

    assert!(!trace.halted);
    assert!(trace
        .stopped
        .as_deref()
        .unwrap_or_default()
        .contains("out of range"));
}
