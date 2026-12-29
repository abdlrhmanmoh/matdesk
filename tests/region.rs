use matdesk::{Session, discovery::inspect};
use std::{collections::HashSet, fs};

fn session(source: &str) -> Session {
    let mut s = Session::default();
    s.apply(source).unwrap();
    s
}
/// Shades at tile positions, skipping texels too close to a region's edge.
fn shades(s: &mut Session, w: u32, h: u32) -> Vec<Option<f32>> {
    let run = s.evaluate(&["r", "core"], w, h).unwrap();
    let (r, core) = (run.get("r").unwrap(), run.get("core").unwrap());
    let at = |x: u32, y: u32| (y * h / 32 * w + x * w / 32) as usize;
    let grid = (0..32).flat_map(|y| (0..32).map(move |x| at(x, y)));
    grid.map(|i| (core.pixels()[i] > 0.5).then(|| r.pixels()[i]))
        .collect()
}

#[test]
fn shades_survive_resolution_and_aspect() {
    // Discs on a regular grid, some of them cut by the tile seams.
    let mut s = session(
        "d=circle(0,0,.36)|tile(6,5); f=flood_fill(d|levels(-.02,.02,1)|invert())
         r=region_random(f,7); core=histogram_scan(d,-.12,0)|invert()",
    );
    let reference = shades(&mut s, 640, 640);
    let distinct: HashSet<_> = reference.iter().flatten().map(|x| x.to_bits()).collect();
    assert_eq!(distinct.len(), 30);
    for (w, h) in [(160, 160), (320, 192), (224, 448), (1024, 512)] {
        let found = shades(&mut s, w, h);
        let both: Vec<_> = found
            .iter()
            .zip(&reference)
            .filter_map(|(a, b)| a.zip(*b))
            .collect();
        assert!(
            both.len() > 150 && both.iter().all(|(a, b)| a == b),
            "{w}x{h}"
        );
    }
    // The seed still matters.
    s.apply("r=region_random(f,8)").unwrap();
    assert!(shades(&mut s, 640, 640) != reference);
}

#[test]
fn irregular_regions_mostly_keep_their_shade() {
    let mut s = session("f=noise(47,9,7)|histogram_scan(.62,0)|flood_fill(); r=region_random(f,1)");
    let shades = |s: &mut Session, n: u32| {
        let run = s.evaluate(&["r"], n, n).unwrap();
        let p = run.get("r").unwrap().pixels();
        let step = n / 128;
        (0..128 * 128)
            .map(|i| p[((i / 128 * step + step / 2) * n + i % 128 * step + step / 2) as usize])
            .collect::<Vec<_>>()
    };
    let (small, large) = (shades(&mut s, 256), shades(&mut s, 1024));
    let both = small
        .iter()
        .zip(&large)
        .filter(|(a, b)| **a > 0. && **b > 0.);
    let (same, all) = both.fold((0, 0), |(s, n), (a, b)| (s + i32::from(a == b), n + 1));
    assert!(all > 1000 && same * 10 > all * 9, "{same} of {all}");
}

#[test]
fn regions_pass_through_aliases_sockets_and_outputs() {
    let dir = std::env::temp_dir().join(format!("matdesk-region-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, text: &str| fs::write(dir.join(name), text).unwrap();
    write(
        "tint.matdesk",
        "graph Tint(r:region,seed=3); out o=region_random(r,$seed); out same=r",
    );
    write("gray.matdesk", "graph Dim(x:gray); out o=x*.5");
    write(
        "root.matdesk",
        "import \"tint.matdesk\"; import \"gray.matdesk\"
         f=noise(1,4)|flood_fill(); alias=f
         t=alias|@Tint(); again=region_random(t.same,3); direct=region_random(f,3)
         dim=@Dim(x=f); plain=f*.5",
    );
    let mut s = Session::default();
    s.load(dir.join("tint.matdesk")).unwrap();
    assert_eq!(
        s.interface(),
        "Tint(r:Region, seed=3) -> o:Gray, same:Region"
    );
    s.load(dir.join("root.matdesk")).unwrap();
    let targets = ["t.o", "again", "direct", "dim", "plain", "alias", "t.same"];
    for _ in 0..2 {
        let run = s.evaluate(&targets, 31, 17).unwrap();
        assert_eq!(run.get("t.o"), run.get("direct"));
        assert_eq!(run.get("again"), run.get("direct"));
        assert_eq!(run.region("t.same"), run.region("f"));
        assert!(std::ptr::eq(
            run.region("alias").unwrap(),
            run.region("f").unwrap()
        ));
        // Regions are not gray, but gray inputs read their preview.
        assert!(run.get("f").is_none());
        let preview = run.region("f").unwrap().preview();
        assert_eq!(run.get("dim"), run.get("plain"));
        for (d, p) in run
            .get("dim")
            .unwrap()
            .pixels()
            .iter()
            .zip(preview.pixels().iter())
        {
            assert_eq!(*d, p * 0.5);
        }
    }
    for (bad, reason) in [
        ("x=region_random(f*1,3)", "expects a region"),
        ("x=@Tint(r=noise(1,4))", "expected Region, got Gray"),
        ("x=@Tint(r=rgb(1,0,0))", "expected Region, got Color"),
        ("f=noise(1,4)", "region"),
    ] {
        let error = s.apply(bad).unwrap_err().to_string();
        assert!(
            error.to_lowercase().contains(&reason.to_lowercase()),
            "{bad}: {error}"
        );
    }
    assert_eq!(s.evaluate(&targets, 31, 17).unwrap().evaluated_count(), 0);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn every_gray_operation_still_accepts_flood_fill() {
    let mut s = session("m=noise(7,4); f=flood_fill(m); p=region_random(f,0); c=rgb(1,0,0)");
    for call in [
        "SRC+1",
        "blur(SRC,.02)",
        "blend(0,SRC,m)",
        "gradient_map(SRC,c,rgb(0,0,1))",
        "normal(SRC,.1)",
        "rotate(SRC,30)",
        "nearest_source(m,SRC)",
        "blend_mode(SRC,m,SRC,3)",
        "gradient_stops(SRC,0,c,1,rgb(0,1,0))",
        "splatter(scatter_layout(1,9,.2,.3,0,SRC),SRC,SRC,SRC)",
        "flood_fill(SRC)",
        "bevel(m,.1,width_map=SRC)",
    ] {
        for (name, source) in [("a", "f"), ("b", "p")] {
            s.apply(&format!("{name}={}", call.replace("SRC", source)))
                .unwrap();
        }
        let run = s.evaluate(&["a", "b"], 23, 17).unwrap();
        assert_eq!(run.get("a"), run.get("b"), "{call}");
        assert_eq!(run.color("a"), run.color("b"), "{call}");
        assert_eq!(run.normal("a"), run.normal("b"), "{call}");
        assert_eq!(run.region("a"), run.region("b"), "{call}");
    }
    let e = inspect("flood_fill").unwrap();
    assert_eq!(e.output, "region");
    assert_eq!(inspect("region_random").unwrap().inputs[0].kind, "region");
}
