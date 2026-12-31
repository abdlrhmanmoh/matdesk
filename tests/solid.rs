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

/// Uneven ground and solids cut from a mask are made anew for every size. Their last bits
/// differ, and each piece decides where the next ones lie.
#[test]
fn neither_uneven_ground_nor_masks_rearrange_a_pile() {
    let source = "g=fractal(4,20,octaves=6,roughness=.6)
low=packed_layout(3,500,.05,.13,360,-.4,small=.4,tight=.4)
top=packed_layout(4,900,.03,.08,360,-.2)
leaf=solid_sheet(fractal(2,4),fractal(6,20),thick=.05)
p=pile(low,g,solid_stone(long=1,flat=.8),leaf,scale=.014,tilt=30,lean=.9)
q=pile(top,p,solid_stone(),tilt=40,settle=3)
x=pile_map(q,height)";
    let (small, middle, large) = (gray(source, 128), gray(source, 384), gray(source, 640));
    for (side, finer) in [(384, middle), (640, large)] {
        let times = side / 128;
        let off = (0..128 * 128).filter(|i| {
            let [x, y] = [i % 128, i / 128].map(|n| n * times + times / 2);
            (small[*i] - finer[y * side + x]).abs() > 0.1
        });
        let off = off.count();
        assert!(off < 128 * 128 / 25, "{off} at {side}");
    }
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
fn strands_point_where_they_are_told() {
    // Along a strand x grows, so on hair that points right it grows to the right.
    let run = |more: &str| {
        let source = format!(
            "p=fibers(0,300,.2,.01{more},spread=0,stand=.2,curl=0,kink=0,clump=0)\nx=pile_map(p,x)"
        );
        let map = gray(&source, 128);
        let slope = |step: usize| {
            (0..128 * 127 - 1)
                .map(|i| map[i + step] - map[i])
                .filter(|d| d.abs() < 0.1)
                .sum::<f32>()
        };
        (slope(1), slope(128))
    };
    let (right, down) = run(",degrees=0");
    assert!(right > 100. && down.abs() < right * 0.2, "{right} {down}");
    let (right, down) = run(",flow=.25,degrees=0");
    assert!(down > 100. && right.abs() < down * 0.2, "{right} {down}");
}

#[test]
fn maps_thin_strands_and_their_mask_is_an_opacity() {
    let map = gray(
        "p=fibers(0,4000,.05,.004,density=smoothstep(u(),.49,.51))\nx=pile_map(p,mask)",
        128,
    );
    let mean = |from: usize| {
        let row = |y: usize| (from..from + 40).map(move |x| y * 128 + x);
        (0..128).flat_map(row).map(|i| map[i]).sum::<f32>() / (128. * 40.)
    };
    assert!(
        mean(12) < 0.01 && mean(76) > 0.3,
        "{} {}",
        mean(12),
        mean(76)
    );
    assert!(map.iter().any(|x| *x > 0.2 && *x < 0.8));
}

#[test]
fn stiff_strands_bridge_hollows() {
    let low = |stiff: &str| {
        let source = format!(
            "p=fibers(wave(8,0),400,.4,.01,scale=.05,degrees=0,spread=0,stand=0,curl=0,kink=0,clump=0,stiff={stiff})\nm=pile_map(p,mask)\nh=pile_map(p,height,full=.05)\nx=h*m+(1-m)"
        );
        gray(&source, 128).into_iter().fold(1., f32::min)
    };
    assert!(
        low("0") < 0.3 && low("1") > 0.4,
        "{} {}",
        low("0"),
        low("1")
    );
}

#[test]
fn strands_are_the_same_on_any_number_of_threads() {
    let source = "p=fibers(fractal(2,4),20000,.1,.003,clump=.5,twist=1)\nx=pile_map(p,height)+pile_map(p,tone)";
    let with = |threads| EngineConfig::new(threads).run(|| gray(source, 200));
    assert_eq!(with(1), with(4));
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
        "x=fibers(0,0,.1,.01)",
        "x=fibers(rgb(1,0,0),9,.1,.01)",
        "x=fibers(0,9,.1,.01,stand=2)",
        "x=pile(grid_layout(2,2),0,solid_stone(),tilt=400)",
    ] {
        assert!(Session::default().apply(bad).is_err(), "{bad}");
    }
    let mut s = Session::default();
    s.apply("x=pile_map(pile(scatter_layout(1,900,.5,.5,0),0,solid_stone()),mask)")
        .unwrap();
    assert!(s.evaluate(&["x"], 16, 16).is_err());
}
