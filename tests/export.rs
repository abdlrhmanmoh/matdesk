use matdesk::{
    Depth, Session,
    export::{self, Depths, Format, Layout, Material, Request},
    inspect::MAPS,
};

const SAMPLES: &str = "low=-.5; high=rgb(2,.5,-1); up=normal(low,1); path=path(0,0,.2,.2,.8,.8)
    spots=flood_fill(gradient())
    base_color=high; normal=up; ao=.5; roughness=.25; metallic=1; height=gradient()*2-.5";

#[test]
fn fields_quantize_by_kind() {
    let mut s = Session::default();
    s.apply(SAMPLES).unwrap();
    let names = ["low", "high", "up", "spots", "path"];
    let run = s.evaluate(&names, 4, 1).unwrap();
    let image = |name| export::display(&run, name).unwrap();
    assert_eq!(
        (image("low").format, image("low").bytes),
        (Format::Gray8, vec![0; 4])
    );
    // Out-of-range components clamp; linear .5 takes the sRGB transfer unless it is data.
    assert_eq!(image("high").bytes, [255, 188, 0].repeat(4));
    let data = export::data(&run, "high", Depth::Eight).unwrap();
    assert_eq!(
        (data.format, data.bytes),
        (Format::Rgb8, [255, 128, 0].repeat(4))
    );
    assert_eq!(image("up").bytes, [128, 128, 255].repeat(4));
    let shades = image("spots").bytes;
    assert_eq!(&shades[..2], [0, 0]);
    assert!(shades[2] == shades[3]);
    let error = export::display(&run, "path").unwrap_err().to_string();
    assert!(error.starts_with("expected a gray, color, normal or region field"));
    for name in ["low", "up", "missing"] {
        assert!(export::data(&run, name, Depth::Eight).is_err());
    }
}

#[test]
fn material_checks_every_map_and_lists_files_in_order() {
    let mut s = Session::default();
    s.apply(SAMPLES).unwrap();
    let run = s.evaluate_outputs(&MAPS, 4, 1).unwrap();
    let images: Vec<_> = Material::new(&run).unwrap().images().collect();
    let names: Vec<_> = images.iter().map(|(name, _)| *name).collect();
    assert_eq!(names[..6], MAPS);
    assert_eq!(names[6..], ["preview"]);
    for (name, image) in &images {
        assert_eq!(image.dimensions, [4, 1]);
        let expected = match *name {
            "height" => Format::Gray16,
            "ao" | "roughness" | "metallic" => Format::Gray8,
            _ => Format::Rgb8,
        };
        assert_eq!(image.format, expected, "{name}");
        if *name != "height" && *name != "preview" {
            assert_eq!(*image, export::display(&run, name).unwrap(), "{name}");
        }
    }
    // Heights -.25, .25, .75 and 1.25 clamp to big-endian 16-bit samples.
    assert_eq!(images[5].1.bytes, [0, 0, 64, 0, 191, 255, 255, 255]);

    let missing: Vec<_> = MAPS.into_iter().filter(|name| *name != "ao").collect();
    let run = s.evaluate_outputs(&missing, 4, 1).unwrap();
    let error = Material::new(&run).err().unwrap();
    assert_eq!(error.to_string(), "expected scalar ao");
}

#[test]
fn an_uncached_session_exports_the_same_samples() {
    let render = |budget: Option<usize>| {
        let mut s = Session::default();
        if let Some(bytes) = budget {
            s.set_cache_budget(bytes);
        }
        s.load("examples/leaves/pair.matdesk").unwrap();
        let run = s.evaluate_outputs(&MAPS, 97, 61).unwrap();
        let images: Vec<_> = Material::new(&run).unwrap().images().collect();
        (images, s.cache_bytes())
    };
    let (cached, _) = render(None);
    let (uncached, bytes) = render(Some(0));
    assert!(cached == uncached);
    assert_eq!(bytes, 0);
}

#[test]
fn deep_normals_change_only_the_normal_map() {
    let mut s = Session::default();
    s.load("examples/leaves/pair.matdesk").unwrap();
    let depths = |deep| Depths {
        fine_normals: deep,
        ..Depths::default()
    };
    let layout = Layout::new(&Request::default(), "x", &s.maps()).unwrap();
    let manifest = |deep| s.manifest(64, 48, &depths(deep), &layout);
    assert!(manifest(false).contains(r#""normal.png","color":"linear","bits":8}"#));
    assert!(manifest(true).contains(r#""normal.png","color":"linear","bits":16}"#));
    let run = s.evaluate_outputs(&MAPS, 64, 48).unwrap();
    let images = |deep| -> Vec<_> {
        let material = Material::new(&run).unwrap().with_depths(depths(deep));
        material.images().collect()
    };
    for ((name, plain), (_, deep)) in images(false).iter().zip(images(true)) {
        if *name != "normal" {
            assert_eq!(*plain, deep, "{name}");
            continue;
        }
        assert_eq!((plain.format, deep.format), (Format::Rgb8, Format::Rgb16));
        let deep = deep.bytes.as_chunks::<2>().0;
        let mut finer = 0;
        for (low, high) in plain.bytes.iter().zip(deep) {
            let high = f64::from(u16::from_be_bytes(*high)) / 257.;
            assert!((f64::from(*low) - high).abs() <= 0.503);
            finer += usize::from((f64::from(*low) - high).abs() > 0.05);
        }
        assert!(finer > 1000, "{finer}");
    }
    let mut s = Session::default();
    s.apply("up=normal(1,1); a=1").unwrap();
    let run = s.evaluate(&["up", "a"], 1, 1).unwrap();
    let up = export::field(&run, "up", Depth::Sixteen).unwrap();
    assert_eq!(up.bytes, [128, 0, 128, 0, 255, 255]);
}

#[test]
fn cli_writes_16_bit_normals_on_request() {
    let dir = std::env::temp_dir().join(format!("matdesk-deep-{}", std::process::id()));
    let graph = "examples/leaves/pair.matdesk";
    let cli = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    };
    // Bit depth and color type from the PNG header.
    let header = |file: std::path::PathBuf| std::fs::read(file).unwrap()[24..26].to_vec();
    let (plain, deep) = (dir.join("a"), dir.join("b"));
    assert!(cli(&[graph, "--pbr", "32", "32", plain.to_str().unwrap()]));
    assert!(cli(&[
        "--normal16",
        graph,
        "--pbr",
        "32",
        "32",
        deep.to_str().unwrap()
    ]));
    assert_eq!(header(plain.join("normal.png")), [8, 2]);
    assert_eq!(header(deep.join("normal.png")), [16, 2]);
    assert_eq!(header(deep.join("base_color.png")), [8, 2]);
    let one = dir.join("n.png");
    let one = one.to_str().unwrap();
    assert!(cli(&[graph, "normal", "16", "16", one, "--normal16"]));
    assert_eq!(header(one.into()), [16, 2]);
    assert!(!cli(&[graph, "height", "16", "16", one, "--normal16"]));
    assert!(!cli(&[graph, "--view", "plane", "32", one, "--normal16"]));
    std::fs::remove_dir_all(dir).unwrap();
}
