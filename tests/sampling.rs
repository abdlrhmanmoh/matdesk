//! `resample=`: one setting, with one set of names, wherever a step reads between texels.
use matdesk::{
    Session,
    discovery::{Origin, nodes},
};
use std::collections::BTreeSet;

const NAMES: &str = "bilinear|nearest|bicubic";
/// Twelve flat shades with hard edges, like an ID map.
const CELLS: &str = "id=floor(voronoi(5,6,6,output=shade)*12)/12
spots=scatter_layout(7,20,.1,.4,360)
disc=1-smoothstep(circle(.5,.5,.4),0,0)
regions=flood_fill(disc)
mx=noise(3,5)-.5
my=noise(4,5)-.5
";

fn render(line: &str) -> Vec<f32> {
    let mut session = Session::default();
    session.apply(&format!("{CELLS}z={line}")).unwrap();
    let run = session.evaluate(&["z"], 97, 80).unwrap();
    run.get("z").unwrap().pixels().to_vec()
}
fn values(line: &str) -> BTreeSet<u32> {
    render(line).into_iter().map(f32::to_bits).collect()
}
fn failure(line: &str) -> String {
    let mut session = Session::default();
    let error = session.apply(&format!("{CELLS}z={line}")).unwrap_err();
    error.to_string()
}

/// Calls that move a labeled picture, without their closing bracket.
const MOVES: &[(&str, &str)] = &[
    ("sample", "sample(id,u()*1.3,v()+u()*.2"),
    ("transform2d", "transform2d(id,.1,.2,30,.7,1.3"),
    ("translate", "translate(id,.013,.027"),
    ("rotate", "rotate(id,27"),
    ("scale", "scale(id,.31,.7"),
    ("mirror", "mirror(translate(id,.013,0,resample=nearest),2"),
    ("symmetry", "symmetry(id,3,2"),
    ("skew", "skew(id,.3"),
    ("polar", "polar(id"),
    ("cartesian", "cartesian(id"),
    ("tile", "tile(id,2,4"),
    ("crop", "crop(id,.1,.2,.33,.41"),
    ("warp", "warp(id,mx,my,.08"),
    ("directional_warp", "directional_warp(id,mx,.1,30"),
    ("slope_warp", "slope_warp(id,mx,.05"),
    ("flow_warp", "flow_warp(id,mx,my,.15"),
    ("region_map", "region_map(regions,id"),
    ("slope_blur", "slope_blur(id,mx,.05,6,mode=min"),
    ("directional_blur", "directional_blur(id,.05,30,mode=max"),
    (
        "pixel_processor",
        "pixel_processor(rotate(id,9,resample=nearest),1,mul,1",
    ),
    ("splatter", "splatter(spots,0,id,disc"),
];

#[test]
fn nearest_invents_no_values_anywhere() {
    let source = values("id | max(0)");
    for (name, call) in MOVES {
        let mut allowed = source.clone();
        allowed.insert(0);
        let nearest = values(&format!("{call},resample=nearest)"));
        assert!(nearest.is_subset(&allowed) && nearest.len() > 5, "{name}");
        // The pixel program and a mirrored picture read texel centers.
        if !["mirror", "pixel_processor"].contains(name) {
            let mixed = values(&format!("{call})"));
            assert!(mixed.len() > 3 * allowed.len(), "{name} {}", mixed.len());
            assert_ne!(
                render(&format!("{call},resample=bicubic)")),
                render(&format!("{call})")),
                "{name}"
            );
        }
        for bilinear in ["bilinear", "0"] {
            assert_eq!(
                render(&format!("{call})")),
                render(&format!("{call},resample={bilinear})")),
                "{name}"
            );
        }
    }
}

#[test]
fn every_operation_that_moves_a_picture_has_the_setting() {
    let mut covered = BTreeSet::new();
    for entry in nodes("").filter(|e| e.origin != Origin::Graph) {
        let settings = entry.inputs.iter().chain(&entry.options);
        let kinds: Vec<_> = settings
            .filter(|i| i.name == "resample")
            .map(|i| i.kind)
            .collect();
        if entry.name == "image" {
            // It reads a file at any size, so it averages by default.
            assert_eq!(kinds, ["area|nearest"]);
            continue;
        }
        let moves = ["transform", "warp", "sampling"].contains(&entry.category);
        assert!(!moves || kinds.len() == 1, "{} needs resample", entry.name);
        for kind in kinds {
            assert!(kind.starts_with(NAMES), "{}: {kind}", entry.name);
            covered.insert(entry.name.to_string());
        }
    }
    let tested: BTreeSet<_> = MOVES.iter().map(|(name, _)| name.to_string()).collect();
    let regions = ["stamp_regions", "stamp_tops"].map(String::from);
    assert_eq!(covered, tested.into_iter().chain(regions).collect());
}

#[test]
fn edges_of_rotated_cells_stay_one_texel_wide_and_even() {
    // Between flat cells an edge detector should see whole steps and nothing else.
    let steps = |mode: &str| {
        let shades = format!("edge_detect(rotate(id*12,27,resample={mode}))");
        let edges = render(&shades);
        let partial = |x: &&f32| (**x - x.round()).abs() > 1e-4;
        (
            edges.iter().filter(partial).count(),
            edges.iter().filter(|x| **x > 0.).count(),
        )
    };
    let (partial, crisp) = steps("nearest");
    assert_eq!(partial, 0);
    let (partial, soft) = steps("bilinear");
    assert!(
        partial > 500 && soft > crisp * 5 / 4,
        "{partial} {soft} {crisp}"
    );
}

#[test]
fn stamps_take_it_too_and_keep_their_old_spelling() {
    for call in [
        "splatter(spots,0,id,disc,blend=max",
        "region_random(stamp_regions(spots,disc",
        "region_random(stamp_tops(spots,id,disc",
    ] {
        let end = if call.starts_with('r') { "),3)" } else { ")" };
        let with = |setting: &str| render(&format!("{call},{setting}{end}"));
        assert_eq!(with("filter=area"), with("resample=area"));
        assert_eq!(with("filter=bilinear"), with("resample=0"));
        for (code, name) in ["bilinear", "nearest", "bicubic", "area"]
            .iter()
            .enumerate()
        {
            let named = with(&format!("resample={name}"));
            assert_eq!(named, with(&format!("resample={code}")));
        }
    }
    // A stamp as large as the tile and not turned lands on texel centers.
    let whole = |mode| render(&format!("splatter(grid_layout(1,1),0,id,resample={mode})"));
    let source = render("id | max(0)");
    for mode in ["nearest", "bicubic"] {
        let stamped = whole(mode);
        let error = stamped.iter().zip(&source).map(|(a, b)| (a - b).abs());
        assert!(error.fold(0., f32::max) < 1e-6, "{mode}");
    }
}

#[test]
fn steps_that_move_nothing_refuse_it_and_say_where_it_belongs() {
    for call in ["blur(id,.1", "streak(id,.1", "levels(id,0,1,1", "noise(3,4"] {
        let error = failure(&format!("{call},resample=nearest)"));
        assert!(
            error.contains("has no resample") && error.contains("move"),
            "{error}"
        );
    }
    let error = failure("@Ridges(resample=nearest)");
    assert!(error.contains("a step inside Ridges"), "{error}");
    let error = failure("rotate(id,27,resample=area)");
    assert!(error.contains("bilinear, nearest, bicubic"), "{error}");
    assert!(failure("rotate(id,27,filter=nearest)").contains("unknown argument"));
    assert!(failure("splatter(spots,0,id,filter=area,resample=area)").contains("duplicate"));
    for wrong in [
        "warp(id,mx,my,.1,resample=3)",
        "splatter(spots,0,id,resample=4)",
    ] {
        assert!(failure(wrong).contains("resample must be 0..="));
    }
}
