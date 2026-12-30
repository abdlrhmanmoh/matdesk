//! Steps that change a layout: each setting does what it says, and nothing else.
use matdesk::Session;

const N: usize = 64;

fn plane(source: &str, name: &str) -> Vec<f32> {
    let mut s = Session::default();
    s.apply(source).unwrap_or_else(|e| panic!("{source}: {e}"));
    let run = s.evaluate(&[name], N as u32, N as u32);
    let run = run.unwrap_or_else(|e| panic!("{source}: {e}"));
    run.get(name).unwrap().pixels().to_vec()
}
fn draw(layout: &str) -> Vec<f32> {
    plane(
        &format!("l={layout}; a=splatter(l,0,.1+u()*.5+v()*.3)"),
        "a",
    )
}
fn roll(pixels: &[f32], dx: usize, dy: usize) -> Vec<f32> {
    (0..N * N)
        .map(|i| pixels[(i / N + N - dy) % N * N + (i % N + N - dx) % N])
        .collect()
}
fn covered(pixels: &[f32]) -> usize {
    pixels.iter().filter(|x| **x > 0.).count()
}
fn close(a: &[f32], b: &[f32]) {
    let worst = a
        .iter()
        .zip(b)
        .map(|(a, b)| (a - b).abs())
        .fold(0., f32::max);
    assert!(worst < 1e-5, "differs by {worst}");
}

#[test]
fn neutral_settings_change_nothing() {
    for layout in [
        "grid_layout(5,3,7,stagger=.5,jitter=.4,scale=.8,degrees=30)",
        "scatter_layout(7,40,.05,.2,360)",
        "ring_layout(3,9,.1)",
    ] {
        let plain = draw(layout);
        for step in ["move", "size", "turn", "keep", "level"] {
            assert_eq!(draw(&format!("{layout} | stamp_{step}()")), plain, "{step}");
        }
        let twice = format!("{layout} | stamp_order() | stamp_order()");
        assert_eq!(draw(&twice), plain);
    }
}

#[test]
fn moves_count_in_cells_and_wrap() {
    let plain = draw("grid_layout(4,8,scale=.7)");
    let moved = |step: &str| draw(&format!("grid_layout(4,8,scale=.7) | stamp_move({step})"));
    close(&moved("x=.5,y=-1.25"), &roll(&plain, 8, N - 10));
    close(&moved("map=1,distance=1,degrees=90"), &roll(&plain, 0, 8));
    // Odd rows, as the grid itself does it.
    close(
        &moved("stagger_x=.5"),
        &draw("grid_layout(4,8,scale=.7,stagger=.5)"),
    );
    // A whole row slides as one, each by its own amount.
    let slid = moved("slide_x=1");
    let row = |k: usize| &slid[k * 8 * N + 4 * N..k * 8 * N + 5 * N];
    let before = &plain[4 * N..5 * N];
    let shift = |k: usize| {
        let first = |r: &[f32]| (0..N).find(|&i| r[i] > 0. && r[(i + N - 1) % N] == 0.);
        assert!(covered(row(k)).abs_diff(covered(before)) <= 4);
        first(row(k)).unwrap() % 16
    };
    let shifts: std::collections::HashSet<_> = (0..8).map(shift).collect();
    assert!(shifts.len() > 3, "{shifts:?}");
    // On other layouts lengths are tiles.
    let scatter = "scatter_layout(7,20,.05,.2,0)";
    let moved = draw(&format!("{scatter} | stamp_move(x=.25)"));
    close(&moved, &roll(&draw(scatter), 16, 0));
}

#[test]
fn stamps_follow_the_slope_of_a_map() {
    // Height rises to the right, so down is left.
    let hill = "h=smoothstep(u(),.1,.9); l=grid_layout(4,4,scale=.5)";
    let step = |s: &str| plane(&format!("{hill} | {s}; a=splatter(l,0,.1+v()*.8)"), "a");
    let plain = step("stamp_move()");
    let moved = step("stamp_move(slope=h,downhill=.25)");
    // The two columns in the middle stand on the slope.
    let middle = |p: &[f32]| {
        (0..N)
            .map(|y| p[y * N + 20..y * N + 32].to_vec())
            .collect::<Vec<_>>()
    };
    assert_eq!(middle(&moved), middle(&roll(&plain, N - 4, 0)));
    // The foot, which is bright, points down the slope: to the left.
    let turned = step("stamp_turn(slope=h)");
    assert!(turned[24 * N + 21] > turned[24 * N + 26]);
    close(&turned[24 * N + 20..24 * N + 28], &{
        let mut foot: Vec<_> = (20..28).map(|y| plain[y * N + 24]).collect();
        foot.reverse();
        foot
    });
}

#[test]
fn sizes_scale_each_side() {
    let area = |step: &str| covered(&draw(&format!("grid_layout(4,2) | stamp_size({step})")));
    assert_eq!(area("x=.5,y=.25"), N * N / 8);
    assert_eq!(area("map=.5"), N * N / 4);
    assert_eq!(area("map=.5,axis=y"), N * N / 2);
    // A cell of 16 by 32 texels keeps a stamp of 16 by 16.
    assert_eq!(area("fit=square"), N * N / 2);
    let loose = area("random=1");
    assert!((N * N / 8..N * N / 2).contains(&loose), "{loose}");
    assert_ne!(area("random_x=1"), area("random_y=1"));
}

#[test]
fn turns_keep_to_their_steps_and_mirrors_leave_no_gap() {
    for (columns, rows) in [(4, 4), (3, 5), (7, 6)] {
        let l = format!("grid_layout({columns},{rows})");
        for step in [
            "random=360,step=90",
            "flip_x=.5,flip_y=.5",
            "degrees=90,flip_x=1",
        ] {
            let full = draw(&format!("{l} | stamp_turn({step})"));
            assert_eq!(covered(&full), N * N, "{columns}x{rows} {step}");
            assert_ne!(full, draw(&l));
        }
    }
    let ramp = |step: &str| {
        plane(
            &format!("a=grid_layout(1,1) | {step} | splatter(0,u())"),
            "a",
        )
    };
    let plain = ramp("stamp_turn()");
    let mirrored: Vec<_> = plain
        .chunks(N)
        .flat_map(|r| r.iter().rev().copied())
        .collect();
    close(&ramp("stamp_turn(flip_x=1)"), &mirrored);
    close(&ramp("stamp_turn(flip_y=1)"), &plain);
    let turned = "stamp_turn(degrees=90) | stamp_turn(map=.75)";
    close(&ramp(turned), &plain);
}

#[test]
fn a_mask_keeps_whole_stamps() {
    let kept = |step: &str| {
        let half = "m=1-histogram_scan(u(),.5,0)";
        let l = format!("{half}; l=grid_layout(5,1,scale=.9) | stamp_keep(m,above=.5,{step})");
        plane(&format!("{l}; a=splatter(l,0,1)"), "a")
    };
    // The middle one of five straddles the edge.
    let stamps = |step: &str| {
        let columns = kept(step);
        (0..5)
            .filter(|k| columns[N * N / 2 + k * N / 5 + N / 10] > 0.)
            .count()
    };
    assert_eq!(stamps("test=inside"), 2);
    assert_eq!(stamps("test=touching"), 3);
    let thinned = draw("grid_layout(16,16) | stamp_keep(random=.25)");
    let share = covered(&thinned) as f32 / (N * N) as f32;
    assert!((share - 0.75).abs() < 0.1, "{share}");
}

#[test]
fn variants_take_turns_or_follow_a_map() {
    let shown = |step: &str| {
        let l = format!("l=grid_layout(4,4) | stamp_pick({step})");
        let p = plane(&format!("{l}; a=splatter(l,0,.2,1,.5,1,.8,1)"), "a");
        let at = |i: usize, j: usize| (p[(j * 16 + 8) * N + i * 16 + 8] * 10.).round() as i32;
        (0..4)
            .map(|j| [0, 1, 2, 3].map(|i| at(i, j)))
            .collect::<Vec<_>>()
    };
    assert_eq!(shown("by=column,count=3"), [[2, 5, 8, 2]; 4]);
    assert_eq!(shown("by=row,count=3"), [2, 5, 8, 2].map(|x| [x; 4]));
    assert_eq!(shown("by=order,count=3")[1], [5, 8, 2, 5]);
    assert_eq!(shown("by=map,map=u()"), [[2, 5, 5, 8]; 4]);
    assert_eq!(shown("by=map,map=1"), [[8; 4]; 4]);
}

#[test]
fn order_decides_what_lies_on_top() {
    let top = |by: &str| {
        let l = format!("l=scatter_layout(3,60,.2,.5,0) | {by}");
        plane(
            &format!("{l}; p=stamp_regions(l,1); a=stamp_value(l,p,size)"),
            "a",
        )
    };
    let mean = |p: &[f32]| p.iter().sum::<f32>() / p.len() as f32;
    let small = mean(&top("stamp_order(by=size)"));
    let large = mean(&top("stamp_order(by=size) | stamp_order()"));
    assert!(small < 0.65 && large > 0.8, "{small} {large}");
    let by_map = "stamp_order(by=map,map=v())";
    assert_ne!(top(by_map), top("stamp_order(by=random)"));
}

#[test]
fn levels_and_values_belong_to_each_stamp() {
    let source = "l=grid_layout(4,4) | stamp_level(level=.8,by=column) | stamp_turn(degrees=90);
        a=splatter(l,0,1); p=stamp_regions(l,1)";
    let a = plane(source, "a");
    let read = |what: &str| plane(&format!("{source}; b=stamp_value(l,p,{what})"), "b");
    let level = read("level");
    close(&a, &level);
    for i in 0..4 {
        assert!((a[i * 16] - 0.8 * i as f32 / 3.).abs() < 1e-6);
    }
    assert_eq!(read("turn")[0], 0.25);
    assert_eq!([read("row")[N * N - 1], read("order")[N * N - 1]], [1.; 2]);
    assert!((read("x")[0] - 0.125).abs() < 1e-6);
}

#[test]
fn rings_stand_where_they_are_told() {
    let marks = |l: &str| {
        plane(
            &format!(
                "l={l}; p=stamp_regions(l,1); a=stamp_value(l,p,order)+.1*smoothstep(p,0,.0001)"
            ),
            "a",
        )
    };
    let lit = |p: &[f32], angle: f32, radius: f32| {
        let (sin, cos) = angle.to_radians().sin_cos();
        let [x, y] = [0.5 + radius * sin, 0.5 - radius * cos].map(|x| (x * N as f32) as usize);
        p[y * N + x] > 0.
    };
    let even = marks("ring_layout(2,8,.08,inner=.2,outer=.4,even=1)");
    assert!((0..8).all(|k| lit(&even, k as f32 * 45., 0.4)));
    assert!((0..4).all(|k| lit(&even, k as f32 * 90., 0.2)));
    assert!(!lit(&even, 45., 0.2));
    let arc = marks("ring_layout(1,3,.08,outer=.4,arc=180)");
    assert!([0., 90., 180.].iter().all(|&a| lit(&arc, a, 0.4)) && !lit(&arc, 270., 0.4));
    // One turn of the spiral ends half way out, where the next one starts.
    let spiral = marks("ring_layout(2,4,.08,inner=0,outer=.4,spiral=1)");
    assert!(lit(&spiral, 0., 0.2) && lit(&spiral, 90., 0.25) && lit(&spiral, 90., 0.05));
}

#[test]
fn dents_cut_into_each_other() {
    let two = "l=grid_layout(2,1) | stamp_size(x=2)";
    let p = |blend: &str| {
        plane(
            &format!("{two}; a=splatter(l,.9,.1+u()*.2,blend={blend})"),
            "a",
        )
    };
    let (min, max) = (p("min"), p("max"));
    assert!(min.iter().all(|x| *x <= 0.3) && max.iter().all(|x| *x == 0.9));
    let sum = p("subtract");
    assert!(sum.iter().all(|x| (0.35..0.65).contains(x)));
}

#[test]
fn impossible_settings_are_refused() {
    let mut s = Session::default();
    for bad in [
        "stamp_size(grid_layout(4,4),x=-1)",
        "stamp_pick(grid_layout(4,4),count=0)",
        "stamp_turn(grid_layout(4,4),flip_x=2)",
        "stamp_move(noise(7,4))",
        "ring_layout(64,1024,1)",
    ] {
        assert!(s.apply(&format!("a={bad}")).is_err(), "{bad}");
    }
    s.apply("a=grid_layout(4,4) | stamp_size(x=16,y=16) | stamp_size(x=2) | splatter(0,1)")
        .unwrap();
    let error = s.evaluate(&["a"], 16, 16).unwrap_err().to_string();
    assert!(error.contains("256 times"), "{error}");
}
