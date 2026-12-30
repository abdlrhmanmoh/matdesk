use matdesk::{
    Session, Surface,
    export::{Depths, Format, Layout, Material, Request, Target},
    inspect::{self, View},
};

const MAPS: &str = "out base_color=rgb(.5,.4,.3); out roughness=.6; out metallic=0; out height=noise($seed,5)
out normal=normal(height,$surface.scale,aspect=$surface.aspect); out ao=ao(height,$surface.scale,aspect=$surface.aspect)";

fn open(source: &str) -> Session {
    let mut s = Session::default();
    s.apply(source).unwrap_or_else(|e| panic!("{e}"));
    s
}
fn fails(source: &str, text: &str) {
    let error = Session::default().apply(source).unwrap_err().to_string();
    assert!(error.contains(text), "{source}: {error}");
}

#[test]
fn meters_replace_hand_written_scale_and_aspect() {
    let mut meters = open(&format!(
        "graph A(seed=3,wide=3)\nsurface(width=$wide,height=2,depth=.03)\n{MAPS}"
    ));
    let by_hand = MAPS
        .replace("$surface.scale", ".015")
        .replace("$surface.aspect", "1.5");
    let mut hand = open(&format!("graph A(seed=3)\n{by_hand}"));
    let size = Surface {
        width: 3.,
        height: 2.,
        depth: 0.03,
    };
    assert_eq!((meters.surface(), hand.surface()), (Some(size), None));
    let (a, b) = (
        meters.evaluate(&["normal", "ao"], 48, 32).unwrap(),
        hand.evaluate(&["normal", "ao"], 48, 32).unwrap(),
    );
    assert_eq!(a.normal("normal"), b.normal("normal"));
    assert_eq!(a.get("ao"), b.get("ao"));
    // Patches keep the size of the document.
    meters.apply("extra=normal(height,$surface.scale)").unwrap();
    assert!(
        meters
            .interface_json()
            .ends_with(r#""surface":{"width":3,"height":2,"depth":0.03,"unit":"m"}}"#)
    );
}

#[test]
fn a_called_graph_sees_only_its_own_size() {
    open(
        "graph A()\nsurface(width=1,height=1,depth=.02)
         local Relief(input:gray,scale: number 0..1 = .5)
         out n=normal(input,$scale)
         end
         h=noise(1,4); out n=@Relief(input=h,scale=$surface.scale).n",
    );
    fails(
        "graph A()\nsurface(width=1,height=1,depth=.02)
         local Relief(input:gray)
         out n=normal(input,$surface.scale)
         end
         out n=@Relief(input=noise(1,4)).n",
        "$surface.scale needs surface(",
    );
}

#[test]
fn bad_sizes_name_their_line() {
    for (line, text) in [
        ("surface(1,1,.1)", "line 2: expected surface(width=1"),
        ("surface(width=1,height=1)", "expected surface("),
        (
            "surface(width=1,height=1,depth=1,depth=1)",
            "duplicate surface.depth",
        ),
        ("surface(width=1,height=1,scale=1)", "expected surface("),
        (
            "surface(width=0,height=1,depth=1)",
            "line 2: surface.width=0: expected meters",
        ),
        ("surface(width=1,height=nan,depth=1)", "surface.height=nan"),
        (
            "surface(width=1,height=$none,depth=1)",
            "unknown parameter $none",
        ),
        (
            "surface(width=1,height=1,depth=1);surface(width=1,height=1,depth=1)",
            "already declared",
        ),
        ("x=$surface.scale", "needs surface("),
        (
            "surface(width=1,height=1,depth=1);x=$surface.size",
            "unknown $surface.size",
        ),
    ] {
        fails(&format!("graph A()\n{line}\nout a=1"), text);
    }
    let error = open("a=1")
        .apply("surface(width=1,height=1,depth=1)")
        .unwrap_err();
    assert!(error.to_string().contains("complete graph"));
    // Neither word was reserved before.
    open("graph A(surface=2)\nsurface = $surface\nout a=surface");
}

#[test]
fn extra_maps_are_exported_only_when_declared() {
    let base = format!("graph A(seed=3)\nsurface(width=1,height=1,depth=.02)\n{MAPS}\n");
    let mut plain = open(&format!("{base}opacity=.5; emissive=.2"));
    assert_eq!(plain.maps(), inspect::MAPS);
    let run = plain.evaluate_outputs(&inspect::MAPS, 8, 8).unwrap();
    assert_eq!(Material::new(&run).unwrap().images().count(), 7);

    let mut full = open(&format!(
        "{base}out opacity=u(); out emissive=rgb(.2,0,2); out subsurface=.25"
    ));
    let maps = full.maps();
    assert_eq!(maps[6..], ["opacity", "emissive", "subsurface"]);
    let run = full.evaluate_outputs(&maps, 8, 8).unwrap();
    let images: Vec<_> = Material::new(&run).unwrap().images().collect();
    let names: Vec<_> = images.iter().map(|(name, _)| *name).collect();
    assert_eq!(names[..9], maps);
    assert_eq!(names[9], "preview");
    assert_eq!(images[6].1.bytes[..2], [16, 48]);
    assert_eq!(images[7].1.format, Format::Rgb8);
    assert_eq!(images[7].1.bytes[..3], [124, 0, 255]);
    assert_eq!(images[8].1.bytes[0], 64);

    for wrong in [
        "out opacity=rgb(1,1,1)",
        "out emissive=1",
        "out subsurface=rgb(0,0,0)",
    ] {
        let mut s = open(&format!("{base}{wrong}"));
        let maps = s.maps();
        let run = s.evaluate_outputs(&maps, 8, 8).unwrap();
        assert!(Material::new(&run).is_err(), "{wrong}");
    }
}

#[test]
fn previews_show_glow_and_cutouts() {
    let base = format!("graph A(seed=3)\nsurface(width=1,height=1,depth=.02)\n{MAPS}\n");
    let render = |extra: &str| {
        let mut s = open(&format!("{base}{extra}"));
        let maps = s.maps();
        let run = s.evaluate_outputs(&maps, 32, 32).unwrap();
        let view = inspect::Material::new(&run)
            .unwrap()
            .render(View::Tiled, 32, View::Tiled.camera())
            .unwrap();
        let flat = Material::new(&run)
            .unwrap()
            .images()
            .last()
            .unwrap()
            .1
            .bytes;
        (view, flat)
    };
    let plain = render("");
    assert_eq!(plain, render("out opacity=1; out emissive=rgb(0,0,0)"));
    let glow = render("out emissive=rgb(1,0,0)");
    let gone = render("out opacity=0; out emissive=rgb(1,0,0)");
    assert!(glow.1.chunks(3).all(|p| p[0] == 255) && glow.0 != plain.0);
    assert!(gone.1.iter().all(|&x| x == gone.1[0]));
}

#[test]
fn the_manifest_describes_the_files() {
    let s = open(&format!(
        "graph Leaf(seed: int = 3 \"Seed\", k=.5)\nsurface(width=.4,height=.2,depth=.006)\n{MAPS}\nout opacity=$k"
    ));
    let manifest = |s: &Session, w, h| {
        let layout = Layout::new(&Request::default(), "x", &s.maps()).unwrap();
        s.manifest(w, h, &Depths::default(), &layout)
    };
    let text = manifest(&s, 64, 32);
    assert!(text.starts_with(concat!(
        r#"{"format":1,"name":"Leaf","pixels":[64,32],"surface":{"width":0.4,"height":0.2,"depth":0.006,"unit":"m"},"#,
        r#""normal":"y_up","parameters":{"seed":"3","k":".5"},"maps":["#
    )));
    assert!(text.contains(r#"{"name":"height","file":"height.png","color":"linear","bits":16}"#));
    assert!(text.contains(r#"{"name":"opacity","file":"opacity.png","color":"linear","bits":8}"#));
    let plain = manifest(&open("a=1"), 4, 4);
    assert!(plain.contains(r#""name":null"#) && plain.contains(r#""surface":null"#));
}

#[test]
fn cli_writes_the_extra_maps_and_the_manifest() {
    let dir = std::env::temp_dir().join(format!("matdesk-card-{}", std::process::id()));
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_matdesk"))
        .args(["examples/leaf_card.matdesk", "--pbr", "48", "48"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    assert_eq!(
        files,
        [
            "ao.png",
            "base_color.png",
            "height.png",
            "material.json",
            "metallic.png",
            "normal.png",
            "opacity.png",
            "preview.png",
            "roughness.png",
            "subsurface.png"
        ]
    );
    let manifest = std::fs::read_to_string(dir.join("material.json")).unwrap();
    for file in files
        .iter()
        .filter(|f| f.ends_with(".png") && *f != "preview.png")
    {
        assert!(manifest.contains(&format!("\"file\":\"{file}\"")), "{file}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn glass_shows_what_lies_behind_it() {
    let base = |surface: &str, extra: &str| {
        let maps = MAPS.to_string();
        open(&format!(
            "graph A(seed=3,k=1.33)\nsurface(width=1,height=1,depth=.02{surface})\n{maps}\n{extra}"
        ))
    };
    let flat = |s: &mut Session| {
        let (maps, ior) = (s.maps(), s.volume().ior);
        let run = s.evaluate_outputs(&maps, 32, 32).unwrap();
        Material::new(&run).unwrap().with_ior(ior).preview().bytes
    };
    let solid = flat(&mut base("", ""));
    assert_eq!(solid, flat(&mut base("", "out transmission=0")));
    let mut clear = base(",ior=$k,thickness=.1", "out transmission=1");
    assert_ne!(solid, flat(&mut clear));
    assert_eq!(clear.volume().ior, 1.33);

    let manifest = |s: &Session, target| {
        let request = Request {
            target,
            ..Request::default()
        };
        let layout = Layout::new(&request, "Pane", &s.maps()).unwrap();
        let stems: Vec<_> = layout.files.iter().map(|f| f.stem.clone()).collect();
        (s.manifest(4, 4, &Depths::default(), &layout), stems)
    };
    let (text, _) = manifest(&clear, Target::Maps);
    assert!(text.contains(r#""transmission":{"ior":1.33,"thickness":0.1,"tint":"base_color"}"#));
    let (text, _) = manifest(&base(",ior=2", ""), Target::Maps);
    assert!(!text.contains("transmission"));
    let (_, stems) = manifest(&clear, Target::Unreal);
    assert!(stems.contains(&"T_Pane_Transmission".into()));

    for wrong in [",ior=.5", ",ior=9", ",thickness=-1", ",glass=1"] {
        let text =
            format!("graph A(seed=3,k=1)\nsurface(width=1,height=1,depth=.02{wrong})\n{MAPS}");
        assert!(
            Session::default().replace_inline(&text, &[]).is_err(),
            "{wrong}"
        );
    }
}

/// A material knows its own depth and size wherever it is called.
#[test]
fn a_called_material_brings_its_depth_and_size() {
    let source = "graph Wall(k=.02)
         surface(width=2,height=1,depth=.04)
         local Tile(depth: number .001..1 = .01)
         surface(width=.5,height=.5,depth=$depth)
         out height=noise(1,4)
         out tone=u()
         end
         local Flat()
         out height=noise(2,4)
         out relief=u()
         end
         a=@Tile(); b=@Tile(depth=$k); c=@Flat()
         ra=a.relief; rb=b.relief*2; rc=c.relief
         out ports=a.height*.25-a.relief
         out numbers=$a.surface.depth*1000+$b.surface.depth*100+$a.surface.across+$a.surface.down*10+$surface.width*100
         out many=tile(a.height,$a.surface.across,$a.surface.down)";
    let mut s = open(source);
    let names = [
        "ports", "numbers", "many", "ra", "rb", "rc", "a.height", "b.height",
    ];
    let run = s.evaluate(&names, 32, 32).unwrap();
    let at = |name: &str, i: usize| run.get(name).unwrap().pixels()[i];
    for i in 0..1024 {
        assert!(at("ports", i).abs() < 1e-6);
        assert!((at("ra", i) - at("a.height", i) * 0.25).abs() < 1e-6);
        assert!((at("rb", i) - at("b.height", i)).abs() < 1e-6);
        // An output of that name is the material's own.
        assert_eq!(at("rc", i), (i % 32) as f32 / 32. + 1. / 64.);
        // 10 mm, 20 mm, four across, two down, two meters wide.
        assert!((at("numbers", i) - (10. + 2. + 4. + 20. + 200.)).abs() < 1e-3);
    }
    let base = "graph W()\nlocal T()\nsurface(width=1,height=1,depth=.01)\nout height=u()\nend\nlocal N()\nout height=u()\nend\n";
    let sized = base.replace("local T", "surface(width=1,height=1,depth=.02)\nlocal T");
    for (text, message) in [
        (
            format!("{base}a=@T()\nout x=$a.surface.across"),
            "needs surface(width=1",
        ),
        (
            format!("{sized}a=@N()\nout x=$a.surface.depth"),
            "states its surface",
        ),
        (
            format!("{sized}out x=$a.surface.depth\na=@T()"),
            "called before",
        ),
        (
            format!("{sized}a=@T()\nout x=$a.surface.color"),
            "unknown $a.surface.color",
        ),
        (format!("{sized}a=@N()\nout x=a.relief"), "a.relief"),
    ] {
        fails(&text, message);
    }
}
