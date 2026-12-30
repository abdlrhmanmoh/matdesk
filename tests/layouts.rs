//! Ready-made piece layouts share one contract: edge, id, px and py.
use matdesk::Session;
use std::collections::{HashMap, HashSet};

const N: usize = 240;

fn planes<const K: usize>(call: &str, ports: [&str; K]) -> [Vec<f32>; K] {
    let mut s = Session::default();
    s.apply(&format!("p={call}")).unwrap();
    ports.map(|port| {
        let name = format!("p.{port}");
        let run = s.evaluate(&[name.as_str()], N as u32, N as u32).unwrap();
        run.get(&name).unwrap().pixels().to_vec()
    })
}

/// Call, pieces per tile, and texels per short side.
const LAYOUTS: [(&str, usize, f32); 9] = [
    ("@Tiles(columns=5,rows=8,joint=0)", 40, 30.),
    ("@Tiles(columns=5,rows=8,stagger=.5,joint=0)", 40, 30.),
    ("@Planks(rows=6,pieces=2,joint=0)", 12, 40.),
    ("@Planks(rows=6,pieces=2,joint=0,upright=1)", 12, 40.),
    ("@Herringbone(repeats=1,ratio=4,joint=0)", 16, 30.),
    ("@Herringbone(repeats=2,ratio=3,joint=0)", 48, 20.),
    ("@Chevron(columns=1,rows=6,slant=2,joint=0)", 12, 33.28),
    ("@BasketWeave(repeats=2,strips=3,joint=0)", 48, 20.),
    ("@Hexagons(columns=4,pairs=2,joint=0)", 16, 60.),
];

#[test]
fn every_piece_has_one_identity_and_the_pieces_fill_the_tile() {
    for (call, count, _) in LAYOUTS {
        let [id, edge] = planes(call, ["id", "edge"]);
        let ids: HashSet<_> = id.iter().map(|x| x.round() as i64).collect();
        assert_eq!(ids.len(), count, "{call}");
        assert!(ids.iter().all(|i| *i >= 0), "{call}");
        assert!(edge.iter().all(|e| *e > -0.05), "{call}");
    }
}

/// Neighbors with different identities sit within a texel of the border, also across the
/// seams, and the middle of a piece is well inside.
#[test]
fn edges_vanish_exactly_where_pieces_meet() {
    for (call, _, short) in LAYOUTS {
        let [id, edge] = planes(call, ["id", "edge"]);
        let mut deepest: HashMap<i64, f32> = HashMap::new();
        for y in 0..N {
            for x in 0..N {
                let i = y * N + x;
                let own = deepest.entry(id[i].round() as i64).or_default();
                *own = own.max(edge[i]);
                for j in [y * N + (x + 1) % N, (y + 1) % N * N + x] {
                    if id[i].round() != id[j].round() {
                        assert!(edge[i].min(edge[j]) * short < 1.6, "{call} at {x},{y}");
                    }
                }
            }
        }
        assert!(deepest.values().all(|d| *d > 0.35), "{call} {deepest:?}");
    }
}

#[test]
fn joints_take_the_same_width_off_every_piece() {
    for (call, _, _) in LAYOUTS {
        let [tight] = planes(call, ["edge"]);
        let [open] = planes(&call.replace("joint=0", "joint=.2"), ["edge"]);
        for (a, b) in tight.iter().zip(&open) {
            assert!((a - b - 0.1).abs() < 1e-3, "{call}");
        }
    }
}

#[test]
fn setts_and_shingles_wrap_and_keep_their_pieces() {
    for (call, count) in [
        ("@Setts(rows=6,columns=5)", 30),
        ("@Courses(rows=6,columns=5)", 30),
        ("@Courses(rows=8,columns=6,arches=2)", 48),
        ("@Setts(rows=8,columns=6,arches=2)", 48),
        ("@Shingles(rows=6,columns=5)", 30),
        ("@Shingles(rows=6,columns=5,round=1)", 30),
    ] {
        let [id, edge] = planes(call, ["id", "edge"]);
        let ids: HashSet<_> = id.iter().map(|x| x.round() as i64).collect();
        assert_eq!(ids.len(), count, "{call}");
        // Steps across the seams stay within those inside the tile.
        let step = |a: usize, b: usize| (edge[a] - edge[b]).abs();
        let across = |x: usize| {
            (0..N)
                .map(|y| step(y * N + x, y * N + (x + 1) % N))
                .sum::<f32>()
        };
        let down = |y: usize| {
            (0..N)
                .map(|x| step(y * N + x, (y + 1) % N * N + x))
                .sum::<f32>()
        };
        let widest = (0..N - 1).map(across).fold(0., f32::max);
        let tallest = (0..N - 1).map(down).fold(0., f32::max);
        assert!(across(N - 1) <= widest * 1.1, "{call}");
        assert!(down(N - 1) <= tallest * 1.1, "{call}");
    }
}

#[test]
fn piece_relief_keeps_joints_low_and_varies_by_piece() {
    let mut s = Session::default();
    s.apply(
        "p=@Tiles(joint=.1); r=@PieceRelief(edge=p.edge,id=p.id,px=p.px,py=p.py)
         q=@PieceRelief(edge=p.edge,id=p.id,px=p.px,py=p.py,chips=0,level=0,tilt=0,dome=0)
         inside=smoothstep(p.edge,.1,.11)",
    )
    .unwrap();
    let mut get = |name: &str| {
        let run = s.evaluate(&[name], 192, 192).unwrap();
        run.get(name).unwrap().pixels().to_vec()
    };
    let [height, flat, edge, inside] = ["r.height", "q.height", "p.edge", "inside"].map(&mut get);
    let mut tops = HashSet::new();
    for i in 0..height.len() {
        if edge[i] < -0.02 {
            assert!(height[i] < 0.6, "{}", height[i]);
        }
        if inside[i] == 1. {
            assert!((flat[i] - 0.72).abs() < 0.01, "{}", flat[i]);
            tops.insert((height[i] * 200.) as i32);
        }
    }
    assert!(tops.len() > 10, "{}", tops.len());
}

#[test]
fn cobbled_street_renders_every_map() {
    let mut s = Session::default();
    s.load("examples/cobbled_street.matdesk").unwrap();
    let maps = [
        "base_color",
        "normal",
        "ao",
        "roughness",
        "metallic",
        "height",
    ];
    let run = s.evaluate(&maps, 128, 96).unwrap();
    let height = run.get("height").unwrap().pixels();
    assert!(height.iter().filter(|h| **h == 0. || **h == 1.).count() < 60);
}

/// Bricks are laid to a line: a course of Courses hardly bends across the tile.
#[test]
fn courses_run_straight() {
    let [py] = planes("@Courses(rows=6,columns=5,joint=0)", ["py"]);
    // The height of the first joint in every column, in course heights.
    let joints: Vec<f32> = (0..N)
        .map(|x| {
            let row = (N / 12..N / 3)
                .find(|y| py[y * N + x] > py[(y + 1) * N + x] + 0.5)
                .unwrap();
            row as f32 * 6. / N as f32
        })
        .collect();
    let lowest = joints.iter().copied().fold(f32::MAX, f32::min);
    let highest = joints.iter().copied().fold(0., f32::max);
    assert!(highest - lowest < 0.12, "{lowest} {highest}");
}
