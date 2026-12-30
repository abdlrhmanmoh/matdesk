use matdesk::{
    Session,
    export::{self, Format, Material},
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
    let data = export::data(&run, "high").unwrap();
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
        assert!(export::data(&run, name).is_err());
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
