use matdesk::{EngineConfig, Session};

const DISC: &str = "disc=circle(.5,.5,.4)|levels(-.004,.004,1)|invert()\n";

fn open(source: &str) -> Session {
    let mut s = Session::default();
    s.apply(source).unwrap_or_else(|e| panic!("{e}"));
    s
}
fn gray(s: &mut Session, name: &str, w: u32, h: u32) -> Vec<f32> {
    let run = s.evaluate(&[name], w, h).unwrap_or_else(|e| panic!("{e}"));
    run.get(name).unwrap().pixels().to_vec()
}
fn mean(pixels: &[f32]) -> f64 {
    pixels.iter().map(|&x| f64::from(x)).sum::<f64>() / pixels.len() as f64
}
fn deviation(pixels: &[f32]) -> f64 {
    let m = mean(pixels);
    let squares: f64 = pixels.iter().map(|&x| (f64::from(x) - m).powi(2)).sum();
    (squares / pixels.len() as f64).sqrt()
}

#[test]
fn a_named_option_fits_anywhere_and_defaults_to_the_old_filter() {
    let mut s = open(&format!(
        "{DISC} l=scatter_layout(3,60,.05,.2,360); n=noise(4,30)
         old=splatter(l,.1,n,disc); same=splatter(l,.1,n,disc,filter=bilinear)
         a=splatter(l,.1,n,disc,filter=area); b=l|splatter(filter=area,.1,n,disc)
         c=splatter(filter=area,layout=l,background=.1,pattern=n,mask=disc)
         d=splatter(l,.1,filter=area,n,disc,1-n,disc); e=splatter(l,.1,n,disc,1-n,disc,filter=area)"
    ));
    let mut px = |name| gray(&mut s, name, 96, 64);
    assert_eq!(px("old"), px("same"));
    let area = px("a");
    assert_ne!(px("old"), area);
    assert_eq!((px("b"), px("c")), (area.clone(), area));
    assert_eq!(px("d"), px("e"));
    for (call, text) in [
        (
            "splatter(l,0,1,filter=area,filter=area)",
            "duplicate splatter.filter",
        ),
        (
            "splatter(l,0,1,filter=box)",
            "unknown splatter.resample box",
        ),
        ("splatter(l,0,1,filter=5)", "resample must be 0..=4"),
        ("splatter(l,0,filter=area)", "at least 1"),
        (
            "splatter(l,0,1,sort=area)",
            "unknown argument splatter.sort",
        ),
    ] {
        let error = s.apply(&format!("x={call}")).unwrap_err().to_string();
        assert!(error.contains(text), "{call}: {error}");
    }
}

#[test]
fn area_keeps_the_average_of_detail_too_fine_to_show() {
    // Grain two texels wide, drawn eight times smaller, cannot be resolved.
    let mut s = open(
        "l=grid_layout(8,8); grain=noise(4,64)
         sharp=splatter(l,0,grain); clean=splatter(l,0,grain,filter=area)
         turned=splatter(scatter_layout(5,400,.1,.1,360),.5,grain,filter=area)",
    );
    let mut px = |name| gray(&mut s, name, 128, 128);
    let (grain, sharp) = (px("grain"), px("sharp"));
    assert!(deviation(&sharp) > 0.7 * deviation(&grain));
    for name in ["clean", "turned"] {
        let clean = px(name);
        assert!((mean(&clean) - mean(&grain)).abs() < 0.01, "{name}");
        assert!(deviation(&clean) < 0.35 * deviation(&grain), "{name}");
    }
}

#[test]
fn area_matches_a_larger_render_scaled_down() {
    let source = format!(
        "{DISC} l=scatter_layout(8,40,.06,.3,360)
         x=splatter(l,.2,fbm(3,5,5,4),disc,filter=area)"
    );
    let mut s = open(&source);
    let small = gray(&mut s, "x", 96, 96);
    let large = gray(&mut s, "x", 768, 768);
    let error: f64 = (0..96 * 96)
        .map(|i| {
            let (x, y) = (i % 96 * 8, i / 96 * 8);
            let sum: f32 = (0..64).map(|k| large[(y + k / 8) * 768 + x + k % 8]).sum();
            f64::from((small[i] - sum / 64.).abs())
        })
        .sum::<f64>()
        / (96. * 96.);
    assert!(error < 0.008, "{error}");
}

#[test]
fn a_stamp_at_full_size_is_the_pattern_itself() {
    let mut s = open("n=noise(4,9); x=splatter(grid_layout(1,1),0,n,filter=area)");
    let (n, x) = (gray(&mut s, "n", 61, 47), gray(&mut s, "x", 61, 47));
    assert!(n.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-6));
}

#[test]
fn what_lies_outside_a_mask_never_shows_through_area() {
    let mut s = open(&format!(
        "{DISC} l=scatter_layout(3,80,.03,.12,360); dirty=disc*.5+(1-disc)*9
         x=splatter(l,.5,dirty,disc,filter=area)"
    ));
    let x = gray(&mut s, "x", 160, 90);
    // Where the mask is partial the pattern is a mix, so allow its own edge only.
    assert!(x.iter().all(|&x| x < 3.));
    let mut s = open(&format!(
        "{DISC} l=scatter_layout(3,80,.03,.12,360); hard=disc|histogram_scan(.5,0)
         x=splatter(l,.5,hard*.5+(1-hard)*9,hard,filter=area)"
    ));
    let x = gray(&mut s, "x", 160, 90);
    assert!(x.iter().all(|&x| (x - 0.5).abs() < 1e-5));
}

#[test]
fn stamps_keep_their_identity_when_others_come_and_go() {
    let shades = |layout: &str, w, h| {
        let mut s = open(&format!(
            "{DISC} ids=stamp_regions({layout},disc); x=region_random(ids,9)"
        ));
        gray(&mut s, "x", w, h)
    };
    let all = shades("scatter_layout(7,50,.05,.2,360)", 120, 120);
    let more = shades("scatter_layout(7,51,.05,.2,360)", 120, 120);
    let changed = all.iter().zip(&more).filter(|(a, b)| a != b).count();
    assert!(changed < 120 * 120 / 20, "{changed}");
    // Thinning uncovers lower stamps; what is still on top keeps its shade.
    let thin = shades("scatter_layout(7,50,.05,.2,360,.5)", 120, 120);
    let distinct = |p: &[f32]| {
        let mut v: Vec<_> = p.iter().map(|x| x.to_bits()).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let known = distinct(&shades("scatter_layout(7,50,.01,.02,0)", 512, 512));
    assert_eq!(known.len(), 51);
    for shades in [&all, &thin] {
        assert!(distinct(shades).iter().all(|x| known.contains(x)));
    }
    // The same piece has the same shade at every size.
    let large = shades("scatter_layout(7,50,.05,.2,360)", 360, 360);
    let same = (0..120 * 120)
        .filter(|i| all[*i] == large[(i / 120 * 3 + 1) * 360 + i % 120 * 3 + 1])
        .count();
    assert!(same > 120 * 120 * 97 / 100, "{same}");
}

#[test]
fn regions_follow_the_top_stamp_and_feed_region_tools() {
    let mut s = open(&format!(
        "{DISC} l=scatter_layout(7,90,.05,.2,360); n=noise(3,6)
         ids=stamp_regions(l,disc,1); part=ids|region_random(4)
         cover=splatter(l,0,1,disc,1,1); flat=region_stat(ids,part)
         ramp=region_gradient(ids); size=region_area(ids)
         opaque=stamp_regions(grid_layout(5,3),1); cells=region_random(opaque,2)"
    ));
    let run = s.evaluate(&["ids", "opaque"], 90, 60).unwrap();
    let labels = run.region("ids").unwrap().labels().to_vec();
    assert_eq!(run.region("opaque").unwrap().count(), 15);
    let cover = gray(&mut s, "cover", 90, 60);
    for (label, cover) in labels.iter().zip(cover) {
        // Earlier stamps can add up past one half where no single one does.
        assert!(*label == 0 || cover > 0.5);
        assert!(*label != 0 || cover < 1.);
    }
    let (part, flat) = (gray(&mut s, "part", 90, 60), gray(&mut s, "flat", 90, 60));
    assert!(part.iter().zip(&flat).all(|(a, b)| (a - b).abs() < 1e-6));
    assert!(
        gray(&mut s, "ramp", 90, 60)
            .iter()
            .all(|x| (0.0..=1.).contains(x))
    );
    assert!(mean(&gray(&mut s, "size", 90, 60)) > 0.);
    for bad in [
        "stamp_regions(n,1)",
        "stamp_regions(l,rgb(1,1,1))",
        "stamp_regions(l)",
    ] {
        assert!(s.apply(&format!("x={bad}")).is_err(), "{bad}");
    }
    let sixteen = |n| format!("x=stamp_regions(l{})", ",1".repeat(n));
    assert!(s.apply(&sixteen(16)).is_ok() && s.apply(&sixteen(17)).is_err());
}

#[test]
fn bands_give_the_same_picture_as_one_worker() {
    let source = format!(
        "{DISC} l=scatter_layout(7,60,.02,.4,360); c=rgb(.2,.4,.9)
         a=splatter(l,0,fbm(2,9,9,3),disc); b=splatter(l,0,fbm(2,9,9,3),disc,filter=area)
         r=region_random(stamp_regions(l,disc,filter=area),3)
         k=splatter(l,rgb(0,0,0),gradient_map(noise(1,9),c,rgb(1,1,1)),disc,filter=area)|grayscale()"
    );
    for name in ["a", "b", "r", "k"] {
        let render = |n| EngineConfig::new(n).run(|| gray(&mut open(&source), name, 521, 257));
        assert_eq!(render(1), render(4), "{name}");
    }
}

#[test]
fn leaf_litter_renders_and_varies_by_leaf() {
    let mut s = Session::default();
    s.load("examples/leaf_litter.matdesk").unwrap();
    let maps = [
        "base_color",
        "height",
        "normal",
        "roughness",
        "ao",
        "metallic",
    ];
    let run = s.evaluate(&maps, 96, 73).unwrap();
    assert!(run.color("base_color").is_some() && run.normal("normal").is_some());
    let leaves = s.evaluate(&["leaves"], 96, 73).unwrap();
    assert!(leaves.region("leaves").unwrap().count() > 100);
}

const PILE: &str = "l=scatter_layout(3,60,.2,.4,360); d=max(circle(.5,.5,.45)*-2,0); m=d | smoothstep(0,.02); k=d | smoothstep(0,.001);";

#[test]
fn piles_keep_the_highest_piece_and_sums_add_every_piece() {
    let mut s = Session::default();
    s.apply(PILE).unwrap();
    s.apply(
        "over=splatter(l,0,d,m); max=splatter(l,0,d,m,blend=max); add=splatter(l,0,d,m,blend=add);
         plain=splatter(l,0,d,m,blend=over,vary=0); low=splatter(l,.4,d,m,blend=max)",
    )
    .unwrap();
    let [over, max, add, plain, low] =
        ["over", "max", "add", "plain", "low"].map(|n| gray(&mut s, n, 96, 64));
    assert_eq!(over, plain);
    for i in 0..over.len() {
        assert!(over[i] <= max[i] + 1e-6 && max[i] <= add[i] + 1e-6);
        assert!(low[i] >= 0.4 - 1e-6);
    }
    assert!(over.iter().zip(&max).any(|(a, b)| b - a > 0.2));
}

/// The region of a texel is the piece whose height the pile shows there.
#[test]
fn tops_name_the_piece_that_shows_through_a_pile() {
    let mut s = Session::default();
    s.apply(PILE).unwrap();
    s.apply(
        "id=stamp_tops(l,d,m,vary=.6)
         flat=splatter(l,0,.9,k,blend=max,vary=.6); own=stamp_tops(l,.9,k,vary=.6)
         level=region_stat(own,flat); shade=region_random(id,2)",
    )
    .unwrap();
    let [flat, level, shade] = ["flat", "level", "shade"].map(|n| gray(&mut s, n, 96, 64));
    // Flat pieces have one height each, apart from antialiased rims.
    let inside = (0..flat.len()).filter(|&i| flat[i] > 0.);
    let even = inside
        .clone()
        .filter(|&i| (level[i] - flat[i]).abs() < 0.06)
        .count();
    let count = inside.count();
    assert!(even * 10 > count * 8, "{even} of {count}");
    let mut levels: Vec<_> = level.iter().map(|x| (x * 1000.) as i32).collect();
    levels.sort_unstable();
    levels.dedup();
    assert!(levels.len() > 12, "{}", levels.len());
    // Every piece gets one shade, and there are many.
    let mut shades: Vec<_> = shade.iter().map(|x| x.to_bits()).collect();
    shades.sort_unstable();
    shades.dedup();
    assert!((12..=61).contains(&shades.len()), "{}", shades.len());
}
