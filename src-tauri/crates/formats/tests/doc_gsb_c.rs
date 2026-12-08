//! Tests for the GSB-to-C decompiler (`gsb_c`), rendered against hand-assembled
//! programs with the documented instruction widths.

use formats::document::gsb_c;

fn header() -> Vec<u8> {
    let mut bytes = vec![0u8; 0x20];
    bytes[0..4].copy_from_slice(&0x56u32.to_le_bytes());
    bytes
}

fn word(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn text(bytes: &mut Vec<u8>, value: &str) {
    // Strings pad to a 4-byte boundary including the NUL.
    bytes.extend_from_slice(value.as_bytes());
    let padded = (value.len() + 4) & !3;
    bytes.extend(std::iter::repeat(0u8).take(padded - value.len()));
}

#[test]
fn a_load_jump_return_script_renders_as_c() {
    let mut bytes = header();
    word(&mut bytes, 0x8022);
    text(&mut bytes, "A.GSB");
    word(&mut bytes, 0x8002);
    word(&mut bytes, 0x14); // target 0x34 = the ret
    word(&mut bytes, 0x8027);
    word(&mut bytes, 0xffff_ffff);

    let lines = gsb_c::decompile(&bytes);
    let joined = lines.join("\n");

    assert!(lines[6] == "void script() {", "{}", joined);
    assert!(lines[7].contains("load(\"A.GSB\")"), "{}", joined);
    assert!(lines[8].contains("goto L0034"), "{}", joined);
    assert_eq!(lines[9], "L0034:");
    assert!(lines[10].contains("return;"), "{}", joined);
    assert_eq!(lines[11], "}");
}

#[test]
fn cmp_followed_by_jcc_folds_into_one_if() {
    let mut bytes = header();
    word(&mut bytes, 0x8015);
    word(&mut bytes, 1);
    word(&mut bytes, 42);
    word(&mut bytes, 0x800d);
    word(&mut bytes, 5);
    word(&mut bytes, 0x800d);
    word(&mut bytes, 7);
    word(&mut bytes, 0x8006);
    word(&mut bytes, 0x8009); // prev < acc
    word(&mut bytes, 0x8003);
    word(&mut bytes, 0x2c); // target 0x4c = the halt
    word(&mut bytes, 0x8082);
    word(&mut bytes, 0xffff_ffff);

    let lines = gsb_c::decompile(&bytes);
    let joined = lines.join("\n");

    assert!(joined.contains("var[1] = 42;"), "{}", joined);
    assert!(joined.contains("acc = 5;"), "{}", joined);
    assert!(joined.contains("acc = 7;"), "{}", joined);
    assert!(
        joined.contains("if (!(prev < acc)) goto L004c;"),
        "cmp+jcc must fold: {}",
        joined
    );
    assert!(
        joined.contains("acc = world_float(); // world+0xa8 as float, simulated 0"),
        "engine reads stay honest: {}",
        joined
    );
    assert!(
        !joined.contains("cond ="),
        "no separate cond line when folded"
    );
}

#[test]
fn a_cmp_not_followed_by_jcc_stays_a_cond_assignment() {
    let mut bytes = header();
    word(&mut bytes, 0x8006);
    word(&mut bytes, 0x8009);
    word(&mut bytes, 0x800d);
    word(&mut bytes, 9);
    word(&mut bytes, 0x8003);
    word(&mut bytes, 0x14); // target 0x34 = the halt
    word(&mut bytes, 0xffff_ffff);

    let lines = gsb_c::decompile(&bytes);
    let joined = lines.join("\n");

    assert!(joined.contains("cond = (prev < acc);"), "{}", joined);
    assert!(joined.contains("acc = 9;"), "{}", joined);
    assert!(joined.contains("if (!cond) goto L0034;"), "{}", joined);
}

#[test]
fn waits_fades_and_float_literals_render_with_their_shape() {
    let mut bytes = header();
    word(&mut bytes, 0x8028);
    word(&mut bytes, 30);
    word(&mut bytes, 0x802a);
    word(&mut bytes, 0); // 0x802a takes one int slot
    word(&mut bytes, 0x8011);
    word(&mut bytes, (1.5f32).to_bits());
    word(&mut bytes, 0x8014);
    word(&mut bytes, 7);
    word(&mut bytes, 0x8012);
    word(&mut bytes, 0xffff_ffff);

    let joined = gsb_c::decompile(&bytes).join("\n");

    assert!(joined.contains("wait_frames(30);"), "{}", joined);
    assert!(joined.contains("fade_in(0);"), "{}", joined);
    assert!(joined.contains("acc = 1.5f;"), "{}", joined);
    assert!(joined.contains("saved = 7;"), "{}", joined);
    assert!(joined.contains("acc = saved;"), "{}", joined);
}

#[test]
fn the_decomp_verified_no_op_group_renders_as_nop() {
    // FUN_7100012e34 groups 0x8000/0x8001/0x8004/0x8005/0x8026 into one case
    // whose body is empty: the cursor advances, nothing else happens.
    let mut bytes = header();
    word(&mut bytes, 0x8001);
    word(&mut bytes, 0xffff_ffff);

    let joined = gsb_c::decompile(&bytes).join("\n");

    assert!(
        joined.contains("nop; // 0x8001 verified empty case"),
        "{}",
        joined
    );
    assert!(
        !joined.contains("op_8001"),
        "no unnamed-op fallback for a verified no-op"
    );
}
