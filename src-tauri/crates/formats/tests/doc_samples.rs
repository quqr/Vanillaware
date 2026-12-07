//! ```text
//! cargo test -p formats --test doc_corpus -- --ignored --nocapture
//! ```

use std::path::{Path, PathBuf};

use formats::document;

fn corpus(env: &str, fallback: &str) -> PathBuf {
    std::env::var(env)
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(fallback))
}

fn files(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    read.flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|value| value.eq_ignore_ascii_case(ext))
        })
        .collect()
}

fn walk(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, ext, out);
        } else if path
            .extension()
            .is_some_and(|value| value.eq_ignore_ascii_case(ext))
        {
            out.push(path);
        }
    }
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn fmd_mesh_scene_has_geometry() {
    let path = PathBuf::from(r"F:\Codes\13\13rim ex\EX DATA\BattleStageModel\BT_STAGE00.fmd");
    if !path.is_file() {
        eprintln!("skipped: {} does not exist", path.display());
        return;
    }
    let bytes = std::fs::read(path).unwrap();
    let scene = document::fmd::mesh_scene(&bytes).expect("mesh scene");

    let meshes: Vec<_> = scene
        .nodes
        .iter()
        .filter_map(|node| node.mesh.as_ref())
        .collect();
    let triangles: usize = meshes.iter().map(|mesh| mesh.indices.len() / 3).sum();
    let with_uv = meshes.iter().filter(|mesh| !mesh.uvs.is_empty()).count();
    let uv_range = meshes
        .iter()
        .flat_map(|mesh| mesh.uvs.iter())
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), value| {
            (lo.min(*value), hi.max(*value))
        });
    let ranges: Vec<_> = meshes
        .iter()
        .flat_map(|mesh| mesh.sub_ranges.iter())
        .collect();
    let textured = ranges.iter().filter(|range| range.page >= 0).count();
    let collision = ranges
        .iter()
        .filter(|range| range.page < 0 && range.rgba[3] == 0)
        .count();
    let untextured = ranges.len() - textured - collision;
    eprintln!(
        "fmd mesh: {} meshes, {} triangles, {} with UV, UV range {:?}, {} sections (textured {} / untextured {} / collision {}), bounds {:?}, truncated {}",
        meshes.len(),
        triangles,
        with_uv,
        uv_range,
        ranges.len(),
        textured,
        untextured,
        collision,
        scene.bounds,
        scene.truncated
    );

    assert!(!meshes.is_empty());
    assert!(triangles > 0);
    assert!(with_uv > 0, "the sample FMD must yield UVs");
    assert!(uv_range.0.is_finite() && uv_range.1.is_finite());
    assert!(scene.bounds.iter().all(|value| value.is_finite()));
    assert!(meshes.iter().all(|mesh| mesh.positions.len() % 3 == 0));
    assert!(meshes.iter().all(|mesh| mesh.uvs.len() % 2 == 0));
    assert!(
        textured > 0,
        "the sample FMD must have a textured draw section"
    );
    assert_eq!(
        collision, 0,
        "collision materials must not enter draw sections"
    );
    assert!(ranges.iter().all(|range| (-1..=3).contains(&range.tex_ref)));
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn fmd_mesh_count_matches_python() {
    let root = corpus("CORPUS_13", r"F:\Codes\13\13rim ex\EX DATA");
    let mut files = Vec::new();
    walk(&root, "fmd", &mut files);
    if files.is_empty() {
        eprintln!("skipped: no .fmd under {}", root.display());
        return;
    }

    let mut meshes = 0usize;
    let mut declared = 0u64;
    let mut parsed = 0usize;
    for path in &files {
        let arena = document::parse_file(path, None).expect("fmd parse");
        meshes += arena.count_field_value("nonEmpty", "true");
        parsed += arena.count_field_value("nonEmpty", "true")
            + arena.count_field_value("nonEmpty", "false");
        declared += arena.sum_field("meshCount");
    }
    eprintln!(
        ".fmd: {} files, declared {declared} meshes, parsed {parsed}, non-empty {meshes}",
        files.len()
    );

    assert_eq!(
        declared, parsed as u64,
        "declared and parsed mesh counts differ"
    );
    if let Ok(expected) = std::env::var("FMD_MESHES") {
        assert_eq!(meshes, expected.parse::<usize>().unwrap());
    }
    assert!(meshes > 0);
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn osb_resources_sample() {
    let dir = corpus("CORPUS_OSB", r"F:\Codes\13\13rim ex\EX DATA\Stage");
    let files = files(&dir, "osb");
    let Some(path) = files.first() else { return };
    let bytes = std::fs::read(path).unwrap();
    let resources = document::osb::resources(&bytes);
    eprintln!("{}: {} resources", path.display(), resources.len());
    for item in resources.iter().take(20) {
        eprintln!("  {item}");
    }
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn osb_scene_sample_has_geometry() {
    let path = PathBuf::from(r"F:\Codes\13\13rim ex\EX DATA\Stage\98siki_2syume.osb");
    if !path.is_file() {
        eprintln!("skipped: {} does not exist", path.display());
        return;
    }
    let bytes = std::fs::read(&path).unwrap();
    let scene = document::osb::scene(&bytes, &path);

    let meshes: Vec<_> = scene
        .nodes
        .iter()
        .filter_map(|node| node.mesh.as_ref())
        .collect();
    let triangles: usize = meshes.iter().map(|mesh| mesh.indices.len() / 3).sum();
    let references: usize = scene
        .nodes
        .iter()
        .filter(|node| node.reference.is_some())
        .count();
    let resolved = scene
        .references
        .iter()
        .filter(|reference| reference.status == "resolved")
        .count();
    eprintln!(
        "osb scene: {} nodes, {} meshes, {} triangles, {} references ({} resolvable), bounds {:?}, truncated {}",
        scene.nodes.len(),
        meshes.len(),
        triangles,
        references,
        resolved,
        scene.bounds,
        scene.truncated
    );

    assert!(scene.nodes.len() > 1);
    assert!(!scene.references.is_empty());
    assert!(
        resolved > 0,
        "the sample OSB references must resolve by relative path"
    );
    assert!(!meshes.is_empty());
    assert!(triangles > 0);
    assert!(scene.bounds.iter().all(|value| value.is_finite()));
    assert!(meshes.iter().all(|mesh| mesh.positions.len() % 3 == 0));
    assert!(scene
        .nodes
        .iter()
        .all(|node| node.transform.iter().all(|value| value.is_finite())));
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn rsc_graph_sample_has_entries() {
    let samples = [
        r"F:\Codes\13\13rim ex\EX DATA\BattleScript\area1_wave1.rsc",
        r"F:\Codes\13\13rim ex\EX DATA\RoundScript\Amiguchi00_30.rsc",
    ];
    for sample in samples {
        let path = PathBuf::from(sample);
        if !path.is_file() {
            eprintln!("skipped: {} does not exist", path.display());
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let graph = document::rsc::graph(&bytes, &path);

        let entries = graph
            .nodes
            .iter()
            .filter(|node| node.kind == "entry")
            .count();
        let scripts = graph
            .nodes
            .iter()
            .filter(|node| node.kind == "script")
            .count();
        let externals = graph
            .nodes
            .iter()
            .filter(|node| node.kind == "external")
            .count();
        let loads = graph
            .edges
            .iter()
            .filter(|edge| edge.label == "loads")
            .count();
        eprintln!(
            "{}: {} nodes (entry {entries}, script {scripts}, external {externals}), {} edges (loads {loads}), truncated {}",
            path.file_name().unwrap().to_string_lossy(),
            graph.nodes.len(),
            graph.edges.len(),
            graph.truncated
        );

        assert_eq!(graph.nodes[0].kind, "file");
        assert!(graph.nodes[0].status.is_none());
        assert!(entries > 0);
        assert!(scripts > 0);
        assert_eq!(graph.edges.len(), entries + scripts + externals);
        assert_eq!(
            externals,
            1 + loads,
            "external = paired .fms plus payload assets"
        );
        assert!(graph
            .nodes
            .iter()
            .filter(|node| node.kind == "external")
            .all(|node| node.status.is_some()));
        assert!(graph
            .edges
            .iter()
            .all(|edge| (edge.from as usize) < graph.nodes.len()));
        assert!(graph
            .edges
            .iter()
            .all(|edge| (edge.to as usize) < graph.nodes.len()));

        if loads > 0 {
            let resolved = graph
                .nodes
                .iter()
                .filter(|node| {
                    node.kind == "external" && node.status.as_deref() == Some("resolved")
                })
                .count();
            assert_eq!(
                resolved,
                1 + loads,
                "every reference must resolve in the corpus"
            );
            assert!(graph
                .nodes
                .iter()
                .any(|node| node.label.eq_ignore_ascii_case("GUI/WARPCIRCLE_MONE.MBS")));
        }
    }
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn scb_tree_has_named_nodes() {
    let path = PathBuf::from(r"F:\Codes\13\13rim dlc ex\Script\Animation.scb");
    if !path.is_file() {
        eprintln!("skipped: {} does not exist", path.display());
        return;
    }

    let arena = document::parse_file(&path, None).expect("scb parse");
    let root_page = arena.page(0, 0, 0, 100).expect("root page");
    let root_id = root_page
        .items
        .iter()
        .find(|node| node.name == "ROOT")
        .map(|node| node.id)
        .expect("ROOT group");

    let page = arena.page(0, root_id, 0, 100).expect("ROOT page");

    let names: Vec<String> = page.items.iter().map(|node| node.name.clone()).collect();
    eprintln!("first 12 nodes: {:#?}", &names[..names.len().min(12)]);

    assert!(
        names.iter().any(|name| name.starts_with("@MONSTER")),
        "a @MONSTER node must appear"
    );
    assert!(
        names.iter().any(|name| name.starts_with("@TITLE")),
        "a @TITLE node must appear"
    );
}

#[test]
#[ignore = "requires the local 13 Sentinels corpus"]
fn fms_text_sample_is_nonempty() {
    let path = PathBuf::from(r"F:\Codes\13\13rim ex\EX DATA\Fms\ScriptText.fms");
    if !path.is_file() {
        eprintln!("skipped: {} does not exist", path.display());
        return;
    }
    let bytes = std::fs::read(path).unwrap();
    let table = document::fms::text_table(&bytes);
    assert_eq!(table.count as usize, table.strings.len());
    assert!(!table.strings.is_empty());
    assert!(table.strings.iter().any(|text| !text.is_empty()));
}
