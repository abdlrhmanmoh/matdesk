use matdesk::{
    Session, catalog,
    discovery::{Origin, inspect, nodes},
};
use std::{
    collections::HashSet,
    fs,
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn parser_inventory_and_runnable_examples() {
    let mut names = HashSet::new();
    let mut counts = [0; 3];
    for e in nodes("") {
        assert!(names.insert(e.name.to_ascii_lowercase()), "{}", e.name);
        assert!(!e.summary.is_empty() && !e.output.is_empty());
        assert!(e.example.contains(&format!("{}(", e.name)));
        counts[match e.origin {
            Origin::Builtin => 0,
            Origin::Catalog => 1,
            Origin::Graph => 2,
        }] += 1;
        let mut session = Session::default();
        session
            .apply(&e.example)
            .unwrap_or_else(|err| panic!("{}: {err}", e.example));
        session
            .evaluate(&["result"], 23, 17)
            .unwrap_or_else(|err| panic!("{}: {err}", e.example));
    }
    assert_eq!(counts, [32, 35, 3]);
    for spec in catalog() {
        let entry = inspect(spec.name).unwrap();
        assert_eq!(entry.origin, Origin::Catalog);
        assert_eq!(entry.signature(false), spec.signature());
    }
    for name in "gradient noise fbm cells circle rounded_box add subtract multiply invert clamp levels histogram_scan edge_detect blur slope_blur slope_warp distance nearest_source bevel flood_fill region_random warp directional_warp rgb gradient_map blend normal ao curvature scatter_layout splatter".split_whitespace() {
        assert_eq!(inspect(name).unwrap().origin, Origin::Builtin);
    }
}

fn cli(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_matdesk"))
        .current_dir(std::env::temp_dir())
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out.stderr);
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn search_and_inspect() {
    assert_eq!(cli(&["--nodes"]).lines().count(), nodes("").count());
    assert_eq!(cli(&["--nodes", "TrAnsForm"]).lines().count(), 11);
    assert_eq!(cli(&["--nodes", "@"]).lines().count(), 3);
    assert_eq!(cli(&["--nodes", "@"]), cli(&["--nodes", "generator"]));
    assert_eq!(cli(&["--nodes", "dirT"]).lines().count(), 1);
    let weathering = cli(&["--nodes", "Weathering"]);
    assert!(weathering.contains("@Dirt(") && weathering.contains("@Stains("));
    assert!(!weathering.contains("@Fabric("));
    assert!(cli(&["--nodes", "textile"]).contains("@Fabric("));
    assert!(cli(&["--nodes", "missing"]).is_empty());
    assert!(inspect("dir").is_none() && inspect("@noise").is_none());
    assert!(cli(&["--inspect", "noise"]).contains("y:integer=x"));
    assert!(cli(&["--inspect", "rotate"]).contains("resample=nearest"));
    assert!(cli(&["--inspect", "blend_mode"]).contains("mode=overlay"));
    assert!(cli(&["--inspect", "stroke"]).contains("path:path"));
    let bevel = cli(&["--inspect", "bevel"]);
    for part in [
        "side:inward|outward=inward",
        "profile:linear|round|smooth|concave|convex=smooth",
        "smoothing:number=0",
        "width_map:gray=1",
    ] {
        assert!(bevel.contains(part), "{bevel}");
    }
    let splatter = inspect("splatter").unwrap();
    assert_eq!((splatter.repeat.len(), splatter.min_repeat), (2, 1));
    assert!(splatter.signature(false).contains("pattern, mask=1, ..."));
    let desc = cli(&["--inspect", "@dirt"]);
    for part in [
        "@Dirt(",
        "seed:integer=47",
        "amount:number=.5",
        "mask:gray",
        "cycles",
        "result=@Dirt()",
    ] {
        assert!(desc.contains(part), "{desc}");
    }
    let out = Command::new(env!("CARGO_BIN_EXE_matdesk"))
        .args(["--inspect", "missing"])
        .output()
        .unwrap();
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("unknown node missing")
    );
}

#[test]
fn embedded_matches_sources_and_reuses_cache() {
    for (name, port) in [("Dirt", "mask"), ("Stains", "mask"), ("Fabric", "height")] {
        let mut direct = Session::default();
        direct
            .load(format!("library/{}.matdesk", name.to_lowercase()))
            .unwrap();
        let mut s = Session::default();
        let patch = format!("a=@{name}(); b=a.{port}");
        s.apply(&patch).unwrap();
        assert_eq!(
            s.evaluate(&["b"], 37, 29).unwrap().get("b"),
            direct.evaluate(&[port], 37, 29).unwrap().get(port)
        );
        s.apply(&patch).unwrap();
        assert!(s.apply("a=@NoSuchGraph()").is_err());
        assert!(s.apply("import \"library/dirt.matdesk\"").is_err());
        assert_eq!(s.evaluate(&["b"], 37, 29).unwrap().evaluated_count(), 0);
    }
}

#[test]
fn trusted_local_override_and_stdin_isolation() {
    let dir = std::env::temp_dir().join(format!("matdesk-discovery-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("root.matdesk");
    fs::write(dir.join("dirt.matdesk"), "graph Dirt(); out custom=.25").unwrap();
    let import = "import \"dirt.matdesk\";";
    fs::write(&file, format!("{import} a=@Dirt(); b=@Fabric()")).unwrap();
    let mut s = Session::default();
    s.load(&file).unwrap();
    s.apply("c=@Dirt().custom").unwrap();
    assert_eq!(
        s.evaluate(&["c", "b"], 9, 7)
            .unwrap()
            .get("c")
            .unwrap()
            .pixels()[0],
        0.25_f32
    );
    fs::write(&file, format!("{import}{import} a=@Dirt()")).unwrap();
    assert!(s.load(&file).is_err());
    fs::write(&file, "a=@Dirt().mask").unwrap();
    s.load(&file).unwrap();
    assert!(s.apply("graph Dirt();out mask=@Dirt()").is_err());
    let mut child = Command::new(env!("CARGO_BIN_EXE_matdesk"))
        .current_dir(&dir)
        .args(["-", "out", "31", "19", "test.png"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"out=@Dirt().mask+@Stains()+@Fabric()")
        .unwrap();
    assert!(child.wait().unwrap().success());
    assert!(dir.join("test.png").exists());
    fs::remove_dir_all(dir).unwrap();
}
