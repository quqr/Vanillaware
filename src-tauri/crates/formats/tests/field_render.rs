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
fn a_placement_set_renders_one_window_without_borrowing_other_sets() {
    let Some(path) = corpus() else {
        eprintln!("no corpus, set CORPUS_UFB");
        return;
    };
    let bytes = std::fs::read(&path).expect("read ufb");
    let layout = field::parse(&bytes).expect("layout");
    let dir = path.parent().expect("directory");

    let sets = field::maps(&layout);
    assert_eq!(sets.len(), 25, "the corpus holds 25 placement sets");

    let target = sets
        .iter()
        .find(|entry| entry.name == "AC00_00P")
        .expect("AC00_00P is present");
    let x0 = field::default_window(&layout, &target.name, 1920.0);
    let load = |pair: &field::Pair| field::read_pair(dir, pair);
    let scene = field::compose_window(&bytes, &layout, &target.name, x0, 1920.0, &load, 1920)
        .expect("the window renders");

    assert_eq!(scene.map, "AC00_00P");
    assert_eq!(
        scene.layers,
        scene.drawn + scene.models + scene.hollow + scene.missing
    );
    assert!(scene.drawn > 0, "nothing was drawn");
    assert_eq!(scene.missing, 0, "every panel resolved");
    assert_eq!(
        scene.raster.width, 1920,
        "1 px = 1 world unit across the window"
    );
    assert!(
        (1..=3840).contains(&scene.raster.height),
        "the window is bounded by the same scale"
    );

    let others = layout
        .pairs
        .iter()
        .enumerate()
        .filter(|(_, pair)| field::family(pair).as_deref() != Some("AC00"))
        .count();
    assert_eq!(
        others,
        39 - 11,
        "AC00 owns 11 pairs, the rest belong elsewhere"
    );
}

#[test]
#[ignore]
fn ucb_shades_by_area_and_by_class_without_moving_the_grid() {
    let Some(ufb) = corpus() else {
        eprintln!("no corpus, set CORPUS_UFB");
        return;
    };
    let ucb = ufb.with_file_name("Field.ucb");
    if !ucb.is_file() {
        eprintln!("no Field.ucb next to the ufb");
        return;
    }
    let bytes = std::fs::read(&ucb).expect("read ucb");

    let area = formats::content::ucb_at(&bytes, formats::content::UcbMode::Area);
    let class = formats::content::ucb_at(&bytes, formats::content::UcbMode::Class);
    let area_map = area.color.as_ref().expect("area image");
    let class_map = class.color.as_ref().expect("class image");

    assert_eq!(
        (area_map.width, area_map.height),
        (class_map.width, class_map.height)
    );
    assert!(
        area_map.legend.contains("area"),
        "area legend names the area id"
    );
    assert!(
        class_map.legend.contains("terrain class"),
        "class legend names the class"
    );
    assert_ne!(
        area_map.rgba, class_map.rgba,
        "the two shadings must not produce the same picture"
    );
}

#[test]
#[ignore]
fn playback_reproduces_a_full_render_frame_by_frame() {
    let Some(path) = corpus() else {
        eprintln!("no corpus, set CORPUS_UFB");
        return;
    };
    let dir = path.parent().expect("directory").to_path_buf();
    let bytes = std::fs::read(&path).expect("read ufb");
    let layout = field::parse(&bytes).expect("layout");
    let load = |pair: &field::Pair| field::read_pair(&dir, pair);

    let (scope, _, x0) = field::default_scope(&layout, 1920.0).expect("a layer set");
    let started = std::time::Instant::now();
    let play = field::Playback::prepare(
        &bytes,
        &layout,
        &scope,
        x0,
        1920.0,
        &load,
        1200,
        field::Render::default(),
    )
    .expect("prepared");
    let prepare = started.elapsed().as_secs_f64() * 1000.0;
    assert!(play.moving > 0, "the window should carry moving props");

    let mut worst = 0i32;
    let mut frames_ms = Vec::new();
    for step in 0..4u64 {
        let clock = step * 15_000;
        let started = std::time::Instant::now();
        let fast = play.frame(clock);
        frames_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        let exact = field::compose_window_with(
            &bytes,
            &layout,
            &scope,
            x0,
            1920.0,
            &load,
            1200,
            field::Render {
                clock,
                terrain: false,
                fog: true,
            },
        )
        .expect("exact");
        assert_eq!(fast.raster.width, exact.raster.width);
        assert_eq!(fast.raster.height, exact.raster.height);
        for (a, b) in fast.raster.rgba.iter().zip(exact.raster.rgba.iter()) {
            worst = worst.max((*a as i32 - *b as i32).abs());
        }
    }
    eprintln!(
        "playback of {scope}: {prepare:.0} ms to prepare, {} bands over {} moving props, {:.1} MB, frames {frames_ms:?}, worst channel {worst}",
        play.moving,
        play.moving,
        play.footprint() as f64 / (1024.0 * 1024.0)
    );
    assert!(
        worst <= 8,
        "a playback frame must match the full render up to rounding (worst {worst})"
    );
    assert!(
        play.footprint() < 200 << 20,
        "the band set must stay small ({})",
        play.footprint()
    );
}

#[test]
#[ignore]
fn fog_tints_a_stage_towards_its_authored_colour() {
    let Some(path) = corpus() else {
        eprintln!("no corpus, set CORPUS_UFB");
        return;
    };
    let dir = path.parent().expect("directory").to_path_buf();
    let bytes = std::fs::read(&path).expect("read ufb");
    let layout = field::parse(&bytes).expect("layout");
    let load = |pair: &field::Pair| field::read_pair(&dir, pair);

    let mut painted = 0usize;
    let mut heavy = 0usize;
    for map in field::maps(&layout).iter().take(12) {
        let scope = map.name.clone();
        let x0 = field::default_window(&layout, &scope, 1920.0);
        let render = |fog: bool| {
            field::compose_window_with(
                &bytes,
                &layout,
                &scope,
                x0,
                1920.0,
                &load,
                600,
                field::Render {
                    clock: 0,
                    terrain: false,
                    fog,
                },
            )
        };
        let (Some(on), Some(off)) = (render(true), render(false)) else {
            continue;
        };
        if on.raster.rgba.len() != off.raster.rgba.len() {
            continue;
        }
        let mut changed = 0usize;
        for (a, b) in on
            .raster
            .rgba
            .chunks_exact(4)
            .zip(off.raster.rgba.chunks_exact(4))
        {
            let worst = (0..4)
                .map(|channel| (a[channel] as i32 - b[channel] as i32).abs())
                .max()
                .unwrap_or(0);
            if worst > 2 {
                changed += 1;
            }
        }
        let share = changed as f64 / on.raster.rgba.len() as f64 * 4.0;
        eprintln!("  {scope}: {:.1}% of pixels take the fog", share * 100.0);
        painted += 1;
        if share > 0.3 {
            heavy += 1;
        }
    }

    assert!(painted > 0, "the corpus renders at least one stage");
    assert!(
        heavy > 0,
        "a night stage should repaint most of its window ({heavy}/{painted})"
    );
}
