//! Solid pieces that fall on a pile.
use matdesk::{EngineConfig, Session};

fn gray(source: &str, size: u32) -> Vec<f32> {
    let mut s = Session::default();
    s.apply(source).unwrap();
    let run = s.evaluate(&["x"], size, size).unwrap();
    run.get("x").unwrap().pixels().to_vec()
}
const BED: &str = "l=packed_layout(3,60,.1,.3,360,-.2)";

#[test]
fn a_ball_rests_on_the_ground_and_a_second_one_on_it() {
    // A path from pole to pole, turned around, is a ball half a tile wide in its stamp.
    let ball = "b=solid_turned(path(0,1,.5,.25,.677,.323,.75,.5,.677,.677,.5,.75))";
    let one = "l=grid_layout(1,1,scale=.8)";
    let top = |more: &str, shown: &str| {
        let source = format!(
            "{ball}\n{one}\np=pile(l,0,b,tilt=0,sink=0,settle=0,lean=0)\n{more}x=pile_map({shown},height,full=1)"
        );
        gray(&source, 129).into_iter().fold(0., f32::max)
    };
    let first = top("", "p");
    assert!((first - 0.4).abs() < 0.01, "{first}");
    let second = top("q=pile(l,p,b,tilt=0,sink=0,settle=0,lean=0)\n", "q");
    assert!((second - 0.8).abs() < 0.02, "{second}");
}

#[test]
fn a_pile_keeps_its_arrangement_at_every_size() {
    let source = format!("{BED}\np=pile(l,0,solid_stone(),tilt=60)\nx=pile_map(p,height)");
    let (small, large) = (gray(&source, 96), gray(&source, 288));
    // The middle texel of nine is at the same place.
    let off = (0..96 * 96).filter(|i| {
        let (x, y) = (i % 96, i / 96);
        (small[*i] - large[(y * 3 + 1) * 288 + x * 3 + 1]).abs() > 0.1
    });
    let off = off.count();
    assert!(off < 96 * 96 / 25, "{off}");
}

#[test]
fn threads_do_not_change_a_pile() {
    let source = format!(
        "{BED}\np=pile(l,fractal(1,5),solid_stone(),solid_rod(),solid_sheet(shape(disc)),tilt=90)\nx=pile_map(p,height)+pile_map(p,x)*.1"
    );
    let with = |threads| EngineConfig::new(threads).run(|| gray(&source, 200));
    assert_eq!(with(1), with(4));
}

#[test]
fn a_bolt_finds_its_side() {
    let rod = "l=grid_layout(3,3,scale=.9)\nr=solid_turned(path(0,0,.5,0,.56,0,.56,1,.5,1))";
    let height = |steady: &str| {
        let source = format!(
            "{rod}\np=pile(l,0,r,tilt=180,sink=0,steady={steady})\nx=pile_map(p,height,full=1)"
        );
        gray(&source, 150).into_iter().fold(0., f32::max)
    };
    assert!(height("1") < 0.6 * height("0"));
}

#[test]
fn a_hole_shows_the_ground() {
    let nut = |hole: &str| {
        let source = format!(
            "n=solid_cut(path(1,0,.1,.1,.9,.1,.9,.9,.1,.9),.2,hole={hole})\np=pile(grid_layout(1,1),0,n,tilt=0)\nx=pile_map(p,mask)"
        );
        gray(&source, 100)[50 * 100 + 50]
    };
    assert_eq!((nut("0"), nut(".4")), (1., 0.));
}

#[test]
fn pictures_layers_and_places_follow_the_pieces() {
    let head = "l=grid_layout(2,1,degrees=90)\ns=solid_sheet(1,curl=0,cup=0,fold=0,twist=0,wave=0)\np=pile(l,0,s,tilt=0)\n";
    // Turned by a quarter, a ramp to the right runs down.
    let map = gray(&format!("{head}x=pile_paint(p,0,u())"), 64);
    let across = map[32 * 64 + 20] - map[32 * 64 + 10];
    let down = map[40 * 64 + 16] - map[24 * 64 + 16];
    assert!(across.abs() < 0.02 && down > 0.1, "{across} {down}");
    let two = gray(
        &format!("{head}q=pile(scatter_layout(1,1,.2,.2,0),p,solid_stone())\nx=pile_map(q,layer)"),
        64,
    );
    assert!(two.contains(&1.) && two.contains(&2.));
}

#[test]
fn the_level_between_the_pieces_follows_their_shape() {
    for flat in ["0", ".9"] {
        let source = format!(
            "{BED}\np=pile(l,0,solid_stone(flat={flat}))\nx=pile_map(p,above,full=.02,fill=.7)"
        );
        let map = gray(&source, 128);
        let share = |keep: fn(f32) -> bool| {
            map.iter().filter(|x| keep(**x)).count() as f64 / map.len() as f64
        };
        assert!((share(|x| x < 0.) - 0.7).abs() < 0.03, "{flat}");
        assert!(share(|x| x > 1.) < 0.01, "{flat}");
    }
}

#[test]
fn refuses_what_it_cannot_pile() {
    for bad in [
        "x=pile(1,0,solid_stone())",
        "x=pile(grid_layout(2,2),0,1)",
        "x=pile_map(u())",
        "x=solid_sheet(path(1,0,0,0,1,0,1,1))",
        "x=solid_cut(u())",
        "x=solid_stone(soft=2)",
        "x=pile(grid_layout(2,2),0,solid_stone(),tilt=400)",
    ] {
        assert!(Session::default().apply(bad).is_err(), "{bad}");
    }
    let mut s = Session::default();
    s.apply("x=pile_map(pile(scatter_layout(1,900,.5,.5,0),0,solid_stone()),mask)")
        .unwrap();
    assert!(s.evaluate(&["x"], 16, 16).is_err());
}
