//! What each program gets: files, names, channels and the numbers in them.
use matdesk::{
    Depth, Session,
    export::{Depths, Format, Image, Layout, Material, Pack, Request, Target},
};

/// Bare metal on the left, paint on the right.
const TEXT: &str = "graph Panel(wear=.5)
metal = 1-smoothstep(u(),.5,.5)
out base_color = blend(rgb(.2,.4,.6),rgb(.9,.5,.25),metal)
out normal = normal_decode(rgb(.6,.7,.9))
out ao = .75
out roughness = .25+v()*.5
out metallic = metal
out height = .5
out opacity = .5+u()*.5
out emissive = rgb(0,.5,0)
";
const SIZE: [u32; 2] = [2, 2];

struct Saved {
    files: Vec<(String, Image)>,
    notes: Vec<String>,
    manifest: String,
    normals: &'static str,
}
fn save(text: &str, request: Request, depths: &Depths) -> Saved {
    let mut s = Session::default();
    s.replace_inline(text, &[]).unwrap();
    let maps = s.maps();
    let layout = Layout::new(&request, s.name().unwrap(), &maps).unwrap();
    let manifest = s.manifest(2, 2, depths, &layout);
    let run = s.evaluate_outputs(&maps, 2, 2).unwrap();
    let material = Material::new(&run).unwrap();
    let mut notes = Vec::new();
    let files = layout.files.iter().map(|file| {
        let (image, filled) = file.image(&run, Some(&material), SIZE, depths).unwrap();
        notes.extend(filled);
        (file.stem.clone(), image)
    });
    let files = files.collect();
    Saved {
        files,
        notes,
        manifest,
        normals: layout.normals(),
    }
}
fn target(target: Target) -> Saved {
    save(
        TEXT,
        Request {
            target,
            ..Request::default()
        },
        &Depths::default(),
    )
}
impl Saved {
    fn names(&self) -> Vec<&str> {
        self.files.iter().map(|(name, _)| name.as_str()).collect()
    }
    fn image(&self, name: &str) -> &Image {
        &self.files.iter().find(|(n, _)| n == name).unwrap().1
    }
}
fn srgb(x: f64) -> u8 {
    let x = if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    };
    (x * 255.).round() as u8
}

#[test]
fn the_default_is_every_map_as_it_is() {
    let saved = target(Target::Maps);
    let maps = "base_color normal ao roughness metallic height opacity emissive";
    assert_eq!(saved.names().join(" "), maps);
    let mut s = Session::default();
    s.replace_inline(TEXT, &[]).unwrap();
    let run = s.evaluate_outputs(&s.maps(), 2, 2).unwrap();
    for (name, image) in Material::new(&run).unwrap().images() {
        if name != "preview" {
            assert_eq!(*saved.image(name), image, "{name}");
        }
    }
    assert!(saved.manifest.contains(r#""normal":"y_up""#) && !saved.manifest.contains("target"));
    assert_eq!(saved.normals, "OpenGL (green up)");
}

#[test]
fn engines_get_their_files_and_channels() {
    let unreal = target(Target::Unreal);
    assert_eq!(
        unreal.names(),
        [
            "T_Panel_BC",
            "T_Panel_N",
            "T_Panel_ORM",
            "T_Panel_H",
            "T_Panel_O",
            "T_Panel_E"
        ]
    );
    // Rows are roughness .375 and .625, columns metal and paint.
    let orm = [[191, 96, 255], [191, 96, 0], [191, 159, 255], [191, 159, 0]].concat();
    assert_eq!(unreal.image("T_Panel_ORM").bytes, orm);
    let up = target(Target::Maps);
    let (up, down) = (&up.image("normal").bytes, &unreal.image("T_Panel_N").bytes);
    for (a, b) in up.as_chunks::<3>().0.iter().zip(down.as_chunks::<3>().0) {
        assert_eq!((a[0], a[2]), (b[0], b[2]));
        // Both can round up from a half.
        assert!([255, 256].contains(&(u32::from(a[1]) + u32::from(b[1]))));
    }
    assert_ne!(up, down);
    assert!(unreal.manifest.contains(r#""target":"unreal""#));
    assert!(unreal.manifest.contains(r#""normal":"y_down""#));
    assert!(unreal.manifest.contains(
        r#"{"name":"orm","file":"T_Panel_ORM.png","color":"linear","bits":8,"channels":["ao","roughness","metallic"]}"#
    ));

    let gltf = target(Target::Gltf);
    assert_eq!(
        gltf.names(),
        [
            "Panel_baseColor",
            "Panel_normal",
            "Panel_occlusionRoughnessMetallic",
            "Panel_height",
            "Panel_emissive"
        ]
    );
    assert_eq!(gltf.image("Panel_occlusionRoughnessMetallic").bytes, orm);
    assert_eq!(gltf.image("Panel_normal").bytes, *up);
    // Coverage travels in the alpha of the color.
    let color = gltf.image("Panel_baseColor");
    assert_eq!(color.format, Format::Rgba8);
    assert_eq!(color.bytes[..4], [srgb(0.9), srgb(0.5), srgb(0.25), 159]);
    let godot = target(Target::Godot);
    assert_eq!(
        godot.names(),
        [
            "Panel_albedo",
            "Panel_normal",
            "Panel_orm",
            "Panel_height",
            "Panel_emission"
        ]
    );

    let unity = target(Target::Unity);
    assert_eq!(
        unity.names(),
        [
            "Panel_BaseMap",
            "Panel_NormalMap",
            "Panel_MaskMap",
            "Panel_HeightMap",
            "Panel_EmissionMap"
        ]
    );
    let mask = unity.image("Panel_MaskMap");
    assert_eq!(mask.format, Format::Rgba8);
    // Metallic, ao, neutral detail and smoothness = 1 - roughness.
    let expected = [
        [255, 191, 128, 159],
        [0, 191, 128, 159],
        [255, 191, 128, 96],
        [0, 191, 128, 96],
    ];
    assert_eq!(mask.bytes, expected.concat());
    assert_eq!(unity.normals, "OpenGL (green up)");
    assert!(unity.notes.is_empty());
}

#[test]
fn the_specular_workflow_is_converted_not_renamed() {
    let saved = target(Target::SpecGloss);
    assert_eq!(
        saved.names(),
        [
            "Panel_diffuse",
            "Panel_normal",
            "Panel_ao",
            "Panel_specular",
            "Panel_glossiness",
            "Panel_height",
            "Panel_opacity",
            "Panel_emissive"
        ]
    );
    // Metal has no diffuse and reflects its color. Paint keeps its color and reflects 4%.
    let diffuse = &saved.image("Panel_diffuse").bytes;
    assert_eq!(diffuse[..3], [0, 0, 0]);
    assert_eq!(diffuse[3..6], [srgb(0.2), srgb(0.4), srgb(0.6)]);
    let specular = &saved.image("Panel_specular").bytes;
    assert_eq!(specular[..3], [srgb(0.9), srgb(0.5), srgb(0.25)]);
    assert_eq!(specular[3..6], [srgb(0.04); 3]);
    assert_eq!(saved.image("Panel_glossiness").bytes, [159, 159, 96, 96]);
    for file in ["diffuse", "specular"] {
        assert!(
            saved
                .manifest
                .contains(&format!(r#""Panel_{file}.png","color":"srgb""#))
        );
    }
    assert!(
        saved
            .manifest
            .contains(r#""Panel_glossiness.png","color":"linear""#)
    );

    // Half metal lies between the two.
    let half = TEXT.replace("out metallic = metal", "out metallic = .5");
    let request = Request {
        target: Target::SpecGloss,
        ..Request::default()
    };
    let saved = save(&half, request, &Depths::default());
    assert_eq!(
        saved.image("Panel_diffuse").bytes[..3],
        [srgb(0.45), srgb(0.25), srgb(0.125)]
    );
    assert_eq!(
        saved.image("Panel_specular").bytes[..3],
        [srgb(0.47), srgb(0.27), srgb(0.145)]
    );
}

#[test]
fn switches_work_without_a_target_and_win_over_it() {
    let request = Request {
        glossiness: true,
        normals_down: Some(true),
        ..Request::default()
    };
    let saved = save(TEXT, request, &Depths::default());
    let names = "base_color normal ao glossiness metallic height opacity emissive";
    assert_eq!(saved.names().join(" "), names);
    assert_eq!(saved.image("glossiness").bytes, [159, 159, 96, 96]);
    assert_eq!(saved.normals, "DirectX (green down)");
    let request = Request {
        target: Target::Unreal,
        normals_down: Some(false),
        ..Request::default()
    };
    assert!(
        save(TEXT, request, &Depths::default())
            .manifest
            .contains("y_up")
    );
    let request = Request {
        target: Target::Unity,
        glossiness: true,
        ..Request::default()
    };
    assert!(
        Layout::new(&request, "x", &["ao"])
            .unwrap_err()
            .contains("unity reads its own")
    );
    for (i, name) in Target::NAMES.iter().enumerate() {
        assert_eq!(Target::parse(name).unwrap() as usize, i);
    }
}

#[test]
fn depths_follow_the_role_and_the_graph() {
    let text = TEXT.replace(
        "roughness = .25+v()*.5",
        "roughness = .25+v()*.5 | bits(16)",
    );
    let mut depths = Depths::default();
    let formats = |target, depths: &Depths| {
        let request = Request {
            target,
            ..Request::default()
        };
        let saved = save(&text, request, depths);
        saved
            .files
            .iter()
            .map(|(name, image)| format!("{name} {:?}", image.format))
            .collect::<Vec<_>>()
    };
    // What the graph asks for one map does not make a packed file bigger.
    assert!(formats(Target::SpecGloss, &depths).contains(&"Panel_glossiness Gray16".into()));
    assert!(formats(Target::Unreal, &depths).contains(&"T_Panel_ORM Rgb8".into()));
    depths.named.insert("orm".into(), Depth::Sixteen);
    assert!(formats(Target::Unreal, &depths).contains(&"T_Panel_ORM Rgb16".into()));
    depths.every = Some(Depth::Sixteen);
    assert!(formats(Target::Unity, &depths).contains(&"Panel_BaseMap Rgba16".into()));
}

#[test]
fn packs_take_steps_numbers_and_opposites() {
    let mut s = Session::default();
    s.apply("ao=u(); roughness=v(); mask=.25; tint=rgb(1,0,0)")
        .unwrap();
    let run = s
        .evaluate(&["ao", "roughness", "mask", "tint"], 4, 2)
        .unwrap();
    let image = |text: &str, depths: &Depths| {
        let request = Request {
            packs: vec![Pack::parse(text)?],
            ..Request::default()
        };
        let layout = Layout::new(&request, "x", &[])?;
        layout.files[0].image(&run, None, [4, 2], depths)
    };
    let (packed, notes) = image("orm", &Depths::default()).unwrap();
    assert_eq!((packed.format, packed.dimensions), (Format::Rgb8, [4, 2]));
    assert_eq!(packed.bytes[..6], [32, 64, 0, 96, 64, 0]);
    assert_eq!(packed.bytes[12..15], [32, 191, 0]);
    assert_eq!(notes, ["orm: metallic is missing, so its channel is 0"]);
    let deep = Depths {
        every: Some(Depth::Sixteen),
        ..Depths::default()
    };
    let (packed, notes) = image("m=mask, 1 ,1-opacity, 1-mask", &deep).unwrap();
    assert_eq!(packed.format, Format::Rgba16);
    assert_eq!(packed.bytes[..8], [64, 0, 255, 255, 0, 0, 191, 255]);
    assert_eq!(notes.len(), 1);
    for (text, error) in [("m=tint,0,0", "not gray"), ("m=height,0,0", "no height")] {
        let failure = image(text, &deep).unwrap_err();
        assert!(failure.contains(error), "{failure}");
    }
    for wrong in [
        "rma",
        "height=ao,0,0",
        "preview=0,0,0",
        "m=ao,0",
        "m=0,0,0,0,0",
        "m=2,0,0",
        "../m=0,0,0",
        "m=a b,0,0",
        "m=,0,0",
        "m=1-,0,0",
    ] {
        assert!(Pack::parse(wrong).is_err(), "{wrong}");
    }
    let twice = vec![Pack::parse("orm").unwrap(); 2];
    let request = Request {
        packs: twice,
        ..Request::default()
    };
    assert!(Layout::new(&request, "x", &[]).is_err());
}

#[test]
fn cli_writes_the_files_of_a_target() {
    let dir = std::env::temp_dir().join(format!("matdesk-target-{}", std::process::id()));
    let out = dir.to_str().unwrap();
    let graph = "examples/leaves/pair.matdesk";
    let cli = |args: &[&str]| {
        let run = std::process::Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .args(args)
            .output()
            .unwrap();
        run.status.success()
    };
    let pbr = [graph, "--pbr", "32", "32", out];
    let with = |extra: &[&'static str]| [&pbr[..], extra].concat();
    for wrong in [
        &["--pack", "orm", "--pack", "orm"][..],
        &["--pack", "m=base_color,0,0"],
        &["--target", "quake"],
        &["--target", "unity", "--gloss"],
        &["--target", "unreal", "--bits", "roughness=16"],
        &["--normals", "up"],
        &["--target"],
    ] {
        assert!(!cli(&with(wrong)), "{wrong:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(cli(&with(&[
        "--target",
        "unity",
        "--bits",
        "mask=16",
        "--pack",
        "m=height,0,1-ao"
    ])));
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    let mask = files.iter().find(|f| f.ends_with("_MaskMap.png")).unwrap();
    let header = |file: &str| std::fs::read(dir.join(file)).unwrap()[24..26].to_vec();
    assert_eq!(header(mask), [16, 6]);
    assert_eq!(header("m.png"), [8, 2]);
    assert!(files.contains(&"preview.png".into()) && files.contains(&"material.json".into()));
    assert!(!cli(&[graph, "height", "8", "8", out, "--pack", "orm"]));
    std::fs::remove_dir_all(dir).unwrap();
}
