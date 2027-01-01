//! Edges that are fields, angles, and regions named by a number.
use matdesk::Session;
use std::collections::{BTreeMap, BTreeSet};

fn session(source: &str) -> Session {
    let mut s = Session::default();
    s.apply(source).unwrap();
    s
}
fn texels(s: &mut Session, name: &str, [w, h]: [u32; 2]) -> Vec<f32> {
    let run = s.evaluate(&[name], w, h).unwrap();
    run.get(name).unwrap().pixels().to_vec()
}

#[test]
fn edges_may_be_fields_and_agree_with_numbers() {
    let mut s = session(
        "x=noise(7,5); low=u()*0+.25; high=u()*0+.75
         a=smoothstep(x,.25,.75); b=smoothstep(x,low,high); c=smoothstep(x,.25,high)
         d=smoothstep(x,low,.5*1.5); own=noise(3,4)*.6
         varied=smoothstep(x,own,own+.1)",
    );
    let a = texels(&mut s, "a", [64, 48]);
    for name in ["b", "c", "d"] {
        assert_eq!(texels(&mut s, name, [64, 48]), a, "{name}");
    }
    let (x, own) = (
        texels(&mut s, "x", [64, 48]),
        texels(&mut s, "own", [64, 48]),
    );
    for (i, y) in texels(&mut s, "varied", [64, 48]).into_iter().enumerate() {
        let t = ((x[i] - own[i]) / 0.1).clamp(0., 1.);
        assert!((y - t * t * (3. - 2. * t)).abs() < 1e-4);
    }
}

#[test]
fn edges_that_meet_or_cross_are_a_step_at_the_lower_one() {
    let mut s = session(
        "x=u(); low=u()*0+.5; same=smoothstep(x,low,low); crossed=smoothstep(x,low,low-.3)
         number=smoothstep(x,.5,.5)",
    );
    let step = texels(&mut s, "number", [40, 3]);
    assert!(step.contains(&0.) && step.contains(&1.));
    assert_eq!(texels(&mut s, "same", [40, 3]), step);
    assert_eq!(texels(&mut s, "crossed", [40, 3]), step);
    // Numbers in the wrong order are a mistake and stay one.
    assert!(s.apply("bad=smoothstep(x,.5,.2)").is_err());
    assert!(s.apply("bad=smoothstep(x,rgb(1,0,0),.2)").is_err());
}

#[test]
fn angles_are_radians_and_come_round() {
    let mut s = session(
        "t=u()*6.2831853; s=sin(t*3); c=cos(t*3); one=s*s+c*c; wave=.5-c*.5; old=wave(3,0)
         y=v()-.5; x=u()-.5; a=atan2(y,x); r=sqrt(x*x+y*y); back=cos(a)*r-x; side=sin(a)*r-y
         none=atan2(x*0,y*0)",
    );
    let near = |s: &mut Session, name: &str, want: f32, slack: f32| {
        for got in texels(s, name, [50, 30]) {
            assert!((got - want).abs() <= slack, "{name} {got}");
        }
    };
    near(&mut s, "one", 1., 1e-6);
    near(&mut s, "back", 0., 1e-6);
    near(&mut s, "side", 0., 1e-6);
    near(&mut s, "none", 0., 0.);
    let (new, old) = (
        texels(&mut s, "wave", [50, 30]),
        texels(&mut s, "old", [50, 30]),
    );
    assert!(new.iter().zip(&old).all(|(a, b)| (a - b).abs() < 1e-5));
    // A whole number of waves closes the tile.
    assert!(s.seams(&["s", "c"]).is_empty());
    s.apply("open=sin(u()*5)").unwrap();
    assert_eq!(s.seams(&["open"]).len(), 1);
}

/// The cells of `voronoi` as regions: nothing between them, and the same ones at every size.
#[test]
fn cells_are_regions_without_gaps_that_keep_their_numbers() {
    let mut s = session(
        "id=voronoi(54,18,output=id); r=id_regions(id); tone=region_random(r,7)
         shade=voronoi(54,18,output=shade); x=voronoi(54,18,output=x); y=voronoi(54,18,output=y)
         near=voronoi(54,18,output=near); length=sqrt(x*x+y*y)-near",
    );
    let mut tones: BTreeMap<u32, u32> = BTreeMap::new();
    let mut first = None;
    for size in [128, 256, 512] {
        let id = texels(&mut s, "id", [size; 2]);
        let tone = texels(&mut s, "tone", [size; 2]);
        for (id, tone) in id.iter().zip(&tone) {
            assert!(id.fract() == 0. && (0. ..324.).contains(id));
            let known = *tones.entry(*id as u32).or_insert(tone.to_bits());
            assert_eq!(known, tone.to_bits(), "cell {id} at {size}");
        }
        let all: BTreeSet<u32> = id.iter().map(|x| *x as u32).collect();
        assert_eq!(*first.get_or_insert(all.clone()), all, "at {size}");
        let run = s.evaluate(&["r"], size, size).unwrap();
        let regions = run.region("r").unwrap();
        assert_eq!(regions.count(), 324);
        assert!(!regions.labels().contains(&0));
    }
    assert!(
        texels(&mut s, "length", [128; 2])
            .iter()
            .all(|x| x.abs() < 1e-5)
    );
}

#[test]
fn a_region_by_number_is_one_piece_across_the_edge() {
    let mut s = session(
        "b=@Tiles(columns=3,rows=2,stagger=.5); r=id_regions(b.id); x=region_value(r,x)
         ramp=region_gradient(r,0); none=id_regions(b.id*0-1); far=u()*0+2e7",
    );
    let run = s.evaluate(&["r", "ramp", "x"], 60, 40).unwrap();
    assert_eq!(run.region("r").unwrap().count(), 6);
    // The shifted row has a tile that the border cuts. Its ramp goes on across it.
    let ramp = run.get("ramp").unwrap().pixels().to_vec();
    let row = &ramp[30 * 60..31 * 60];
    assert!(row[59] < row[0] && row[0] - row[59] < 0.1, "{row:?}");
    let run = s.evaluate(&["none"], 9, 9).unwrap();
    assert_eq!(run.region("none").unwrap().count(), 0);
    s.apply("bad=region_random(id_regions(far),1)").unwrap();
    assert!(s.evaluate(&["bad"], 9, 9).is_err());
}
