//! Ready-made surfaces, weaves and sheet metal: bounded, seamless and complete materials.
use matdesk::Session;

const N: usize = 256;

fn plane(text: &str, port: &str, size: usize) -> Vec<f32> {
    let mut s = Session::default();
    s.apply(text).unwrap();
    let run = s.evaluate(&[port], size as u32, size as u32).unwrap();
    run.get(port).unwrap().pixels().to_vec()
}

/// Largest mean step between neighboring columns and rows inside, and the ones at the seams.
fn steps(field: &[f32]) -> [(f32, f32); 2] {
    let line = |f: &dyn Fn(usize, usize) -> f32, at: usize| {
        (0..N)
            .map(|k| (f(at, k) - f((at + 1) % N, k)).abs())
            .sum::<f32>()
            / N as f32
    };
    let column = |x: usize, y: usize| field[y * N + x];
    let row = |y: usize, x: usize| field[y * N + x];
    let widest =
        |f: &dyn Fn(usize, usize) -> f32| (0..N - 1).map(|i| line(f, i)).fold(0., f32::max);
    [
        (line(&column, N - 1), widest(&column)),
        (line(&row, N - 1), widest(&row)),
    ]
}

#[test]
fn surfaces_are_bounded_and_tile() {
    for call in [
        "@Aggregate(count=1500,size=.06)",
        "@Gravel(count=900,size=.08)",
        "@Leather(columns=20,rows=15)",
        "@Plaster(trowel=.3)",
        "@Cloth(repeats=8)",
        "@Cloth(repeats=5,over=3,under=1)",
        "@Cloth(repeats=4,over=4,under=1,step=2)",
        "@Knit(columns=9,rows=13)",
        "@CableKnit()",
        "@CableKnit(braid=1,cables=2,crossings=2,mirror=1)",
        "@CableKnit(strand=1,rib=0,gutter=2,smooth=0,lift=1,turn=1,crossings=3)",
        "@KnitCord(line=path(0,1,0,.5,.3,.3,.7,.7,1,.5))",
        "@Perforated()",
        "@Perforated(slot=3,columns=5,rows=12,size=.8)",
        "@TreadPlate(repeats=5)",
        "@Corrugated(panels=2)",
        "@Corrugated(square=1)",
        "@WireMesh()",
        "@RustBloom()",
        "@FlushStones()",
        "@FlushStones(scale=3,relief=1)",
        "@Water()",
        "@Rock()",
        "@Ledges()",
        "@Ledges(slabs=2,beds=3,steps=1,chipped=1,cracks=1)",
        "@MudPlates()",
        "@MudPlates(scale=2,width=.15,fine=1)",
        "@Rock(layered=0,erosion=1)",
        "@Rock(scale=2,layers=5,layered=1,fracture=1)",
        "@WindRipples()",
        "@WindRipples(rows=9,wander=1,steep=1,strength=1)",
        "@DriedMud()",
        "@SnowCover()",
        "@SnowCover(wind=1,drifts=1,clumps=1)",
        "@MossClumps()",
        "@CastGlass()",
        "@CastGlass(ribs=7,reeded=0,hammered=1,bubbles=200)",
        "@LeadedPanes()",
        "@Water(waves=1,choppiness=1,scale=2,across=1)",
        "@Water(waves=0,drops=200)",
        "@Hide()",
        "@Hide(columns=40,rows=9,stretch=1)",
        "@Chippings(count=2000,size=.07)",
        "@SplitWood()",
        "@SplitWood(splits=1,knots=12)",
        "@DenimWeave(repeats=16)",
    ] {
        let height = plane(&format!("p={call}"), "p.height", N);
        assert!(height.iter().all(|h| (0.0..=1.0).contains(h)), "{call}");
        let mean = height.iter().sum::<f32>() / height.len() as f32;
        assert!((0.03..0.97).contains(&mean), "{call} {mean}");
        for (seam, inside) in steps(&height) {
            assert!(seam <= inside * 1.15, "{call} {seam} {inside}");
        }
    }
}

/// A thread that passes over `over` crossings and under `under` shows about that share of the
/// cloth, less where it bends down early.
#[test]
fn weave_shares_follow_over_and_under() {
    for (over, under, step) in [(1, 1, 1), (2, 2, 1), (3, 1, 1), (4, 1, 2)] {
        let call = format!("p=@Cloth(over={over},under={under},step={step},repeats=8,slub=0)");
        let warp = plane(&call, "p.warp", N);
        let share = warp.iter().sum::<f32>() / warp.len() as f32;
        let expected = over as f32 / (over + under) as f32;
        assert!((share - expected).abs() < 0.12, "{call} {share}");
    }
}

#[test]
fn holes_and_gaps_match_their_size() {
    let hole = plane("p=@Perforated(columns=4,rows=4,size=.5)", "p.hole", N);
    let share = hole.iter().sum::<f32>() / hole.len() as f32;
    assert!(
        (share - std::f32::consts::PI * 0.0625).abs() < 0.01,
        "{share}"
    );
    let gap = plane("p=@WireMesh(columns=4,rows=4,wire=.3)", "p.gap", N);
    let share = gap.iter().sum::<f32>() / gap.len() as f32;
    assert!((share - 0.49).abs() < 0.03, "{share}");
}

/// Boards show different parts of the log, and the figure holds at another resolution.
#[test]
fn wood_differs_by_board_and_keeps_its_figure() {
    let text = "p=@Planks(rows=4,pieces=1); w=@WoodGrain(id=p.id,px=p.px,py=p.py,board=.25)";
    let small = plane(text, "w.late", 256);
    let large = plane(text, "w.late", 512);
    let mean = |f: &[f32], n: usize, row: usize| {
        let h = n / 4;
        f[row * h * n..(row + 1) * h * n].iter().sum::<f32>() / (h * n) as f32
    };
    let boards: Vec<f32> = (0..4).map(|r| mean(&small, 256, r)).collect();
    for (row, value) in boards.iter().enumerate() {
        assert!((value - mean(&large, 512, row)).abs() < 0.02, "{row}");
    }
    let (first, rest) = small.split_at(256 * 64);
    let differ = first
        .iter()
        .zip(rest)
        .filter(|(a, b)| (**a - **b).abs() > 0.2)
        .count();
    assert!(differ > first.len() / 20, "{differ}");
}

#[test]
fn surface_materials_render_every_map() {
    for name in [
        "oak_floor",
        "water_surface",
        "rock_cliff",
        "desert_sand",
        "cracked_mud",
        "fresh_snow",
        "weathered_concrete",
        "short_fur",
        "cut_carpet",
        "wool_felt",
        "straw_bed",
        "mown_lawn",
        "woolly_sweater",
        "crushed_stone",
        "woodland_floor",
        "bark_mulch",
        "workshop_bolts",
        "settled_snow",
        "river_stones",
        "autumn_leaves",
        "forest_moss",
        "snowy_cobbles",
        "mossy_brick",
        "dusty_tiles",
        "frosted_glass",
        "reeded_glass",
        "stained_glass",
        "dirty_glass",
        "wet_window",
        "wet_asphalt",
        "washed_concrete",
        "stone_chippings",
        "blue_denim",
        "cable_sweater",
        "saddle_leather",
        "barn_wood",
        "tin_roof",
        "rusting_paint",
        "old_brick",
        "broken_plaster",
        "quarry_tiles",
        "terrazzo_tiles",
        "asphalt_road",
        "limestone_paving",
        "crazy_paving",
        "painted_steel",
    ] {
        let mut s = Session::default();
        s.load(format!("examples/{name}.matdesk")).unwrap();
        let maps = [
            "base_color",
            "normal",
            "ao",
            "roughness",
            "metallic",
            "height",
        ];
        let run = s.evaluate(&maps, 128, 128).unwrap();
        let height = run.get("height").unwrap().pixels();
        let clipped = height.iter().filter(|h| **h == 0. || **h == 1.).count();
        assert!(clipped < 330, "{name} {clipped}");
    }
}

/// Pools are level, sit in the low ground, and grow with the level; the damp band surrounds them.
#[test]
fn water_fills_the_low_ground() {
    let mut last = 0.;
    for level in [0.35, 0.5, 0.65] {
        let text = format!("g=fractal(3,4); p=@WaterLevel(ground=g,level={level},drain=0,damp=.5)");
        let [ground, water, wet, height] =
            ["g", "p.water", "p.wet", "p.height"].map(|port| plane(&text, port, N));
        for i in 0..ground.len() {
            assert!(wet[i] >= water[i]);
            if ground[i] < level - 0.03 {
                assert!(water[i] > 0.99 && (height[i] - level).abs() < 0.02);
            }
            if ground[i] > level + 0.03 {
                assert!(water[i] < 0.01 && (height[i] - ground[i]).abs() < 1e-4);
            }
        }
        let share = water.iter().sum::<f32>();
        assert!(share > last && wet.iter().sum::<f32>() > share * 1.05);
        last = share;
    }
}

/// Waves have narrow crests and wide troughs: the surface spends more area below its middle.
#[test]
fn waves_are_sharper_on_top() {
    let height = plane("p=@Water(waves=1,choppiness=1)", "p.height", N);
    let mut sorted = height.clone();
    sorted.sort_by(f32::total_cmp);
    let at = |share: f32| sorted[(share * (sorted.len() - 1) as f32) as usize];
    assert!(at(0.98) - at(0.5) > (at(0.5) - at(0.02)) * 1.15);
}

/// The layer grows with the amount, prefers flat ground and hollows on a floor and upper edges on a wall.
#[test]
fn settle_lies_where_it_can_rest() {
    let share = |text: &str, port: &str| {
        let mask = plane(text, port, N);
        mask.iter().sum::<f32>() / mask.len() as f32
    };
    let mut last = -1.;
    for amount in ["0", ".35", ".6", "1"] {
        let now = share(
            &format!("g=fractal(3,4); p=@Settle(ground=g,amount={amount})"),
            "p.mask",
        );
        assert!(now > last, "amount {amount}: {now} after {last}");
        last = now;
    }
    assert!(share("g=fractal(3,4); p=@Settle(ground=g,amount=0)", "p.mask") < 0.02);
    assert!(last > 0.95);
    // A wall of smooth bumps: the half that faces the top of the tile holds more.
    let wall = "g=wave(1,1); p=@Settle(ground=g,amount=.5,upright=1,breakup=0,grit=0,hollows=0)";
    let [mask, ground] = ["p.mask", "g"].map(|port| plane(wall, port, N));
    let (mut upper, mut lower) = (0., 0.);
    for y in 0..N {
        for x in 0..N {
            let above = ground[((y + N - 1) % N) * N + x];
            let below = ground[((y + 1) % N) * N + x];
            if above < below - 1e-4 {
                upper += mask[y * N + x];
            } else if above > below + 1e-4 {
                lower += mask[y * N + x];
            }
        }
    }
    assert!(upper > lower * 3., "{upper} against {lower}");
}

/// Sand drops faster behind a crest than it climbs before it.
#[test]
fn ripples_are_steeper_on_the_sheltered_side() {
    let height = plane(
        "p=@WindRipples(steep=1,dunes=0,grain=0,wander=.2)",
        "p.height",
        256,
    );
    let (mut rise, mut fall) = (0usize, 0usize);
    for y in 0..256 {
        for x in 0..256 {
            let step = height[((y + 1) % 256) * 256 + x] - height[y * 256 + x];
            if step > 0. {
                rise += 1;
            } else {
                fall += 1;
            }
        }
    }
    assert!(rise.abs_diff(fall) > 256 * 256 / 12, "{rise} {fall}");
}

/// A smooth cable swings all along; a quick one keeps its strands upright between crossings.
#[test]
fn cables_curve_or_run_straight() {
    let coordinates = |smooth: &str| {
        plane(
            &format!("s=@CableStrand(x=(u()-.5)*8,y=v()*24,q=v()*2,smooth={smooth})"),
            "s.across",
            N,
        )
    };
    // How far the center line moves over the first sixth of a crossing.
    let center = |f: &[f32], y: usize| {
        let row = &f[y * N..(y + 1) * N];
        (0..N)
            .min_by(|&a, &b| row[a].abs().total_cmp(&row[b].abs()))
            .unwrap() as f32
    };
    let (curve, straight) = (coordinates("1"), coordinates("0"));
    let moved = |f: &[f32]| (center(f, N / 2 + 1) - center(f, N / 2 + N / 12)).abs();
    assert!(
        moved(&curve) > moved(&straight) + 1.,
        "{} {}",
        moved(&curve),
        moved(&straight)
    );
    // Both strands swing to the same two places.
    assert!((center(&curve, 1) - center(&straight, 1)).abs() < 3.);
}
