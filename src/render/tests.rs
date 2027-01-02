use super::*;
use crate::{Mesh, Session, model::Sets};

const PLAIN: &str = "graph Plain()\nout height = .5\nout normal = normal(height,.02)\nout ao = 1\nout base_color = rgb($c,$c,$c)\nout roughness = $r\nout metallic = $m";

/// A ball or wall of one color.
fn tile(color: f32, rough: f32, metal: f32, settings: &Settings) -> Studio {
    let text = PLAIN
        .replace("$c", &color.to_string())
        .replace("$r", &rough.to_string())
        .replace("$m", &metal.to_string());
    let mut session = Session::default();
    session.apply(&text).unwrap();
    let maps = session.packed([8; 2]).unwrap().remove(0);
    let run = session.evaluate(&["height"], 8, 8).unwrap();
    Studio::tile(
        maps,
        &run,
        Relief::default(),
        None,
        crate::Volume::default(),
        settings,
    )
    .unwrap()
}
fn settings(pairs: &[(&str, &str)]) -> Settings {
    let mut out = Settings::default();
    for (key, text) in pairs {
        out.set(key, text, |_| unreachable!()).unwrap();
    }
    out
}
fn go(_: Option<f32>) -> bool {
    true
}
/// The same light from everywhere.
fn even(level: u8) -> Sky {
    let head = b"#?RADIANCE\n\n-Y 8 +X 8\n".to_vec();
    let data = [head, [level, level, level, 128].repeat(64)].concat();
    Sky::Picture(Arc::new(Panorama::parse(&data, "even.hdr").unwrap()))
}

#[test]
fn a_white_ball_cannot_be_seen_in_even_light() {
    for (rough, metal) in [(0.1, 0.), (0.5, 0.), (0.2, 1.), (0.9, 1.)] {
        let settings = Settings {
            sky: even(128),
            ..settings(&[
                ("lamps", "off"),
                ("backdrop", "off"),
                ("tone", "linear"),
                ("samples", "256"),
                ("denoise", "off"),
                ("bounces", "32"),
            ])
        };
        let picture = tile(1., rough, metal, &settings)
            .shoot([24; 2], &settings, &go)
            .unwrap()
            .unwrap();
        // Half of white, 188 on a screen.
        let count = picture.pixels.len() as f32;
        let mean = picture.pixels.iter().map(|x| f32::from(*x)).sum::<f32>() / count;
        assert!((mean - 188.).abs() < 1.5, "{rough} {metal}: {mean}");
        assert!(
            picture.pixels.iter().all(|x| x.abs_diff(188) < 14),
            "{rough} {metal}: {:?}",
            picture.pixels
        );
    }
}
#[test]
fn white_glass_cannot_be_seen_either() {
    let settings = Settings {
        sky: even(128),
        ..settings(&[
            ("lamps", "off"),
            ("backdrop", "off"),
            ("tone", "linear"),
            ("samples", "512"),
            ("denoise", "off"),
        ])
    };
    let model = Arc::new(Model::new(&Mesh::block(), 1, Sets::Auto).unwrap());
    for thickness in [0., 0.1] {
        let glass = || Maps::glass(0.);
        let maps = (0..model.sets().len().max(1)).map(|_| glass()).collect();
        let volume = crate::Volume {
            ior: 1.5,
            thickness,
            ..Default::default()
        };
        let studio = Studio::model(Arc::clone(&model), maps, volume).unwrap();
        let picture = studio.shoot([24, 16], &settings, &go).unwrap().unwrap();
        let count = picture.pixels.len() as f32;
        let mean = picture.pixels.iter().map(|x| f32::from(*x)).sum::<f32>() / count;
        assert!((mean - 188.).abs() < 2., "{thickness}: {mean}");
    }
}
#[test]
fn a_lamp_of_strength_one_shows_a_wall_as_it_is() {
    let settings = settings(&[
        ("shape", "wall"),
        ("sky", "none"),
        ("lamp", "yaw:0,pitch:0,size:.1,distance:40,kelvin:6500"),
        ("lamps", "off"),
        (
            "lamp",
            "yaw:0,pitch:0,size:.1,distance:40,kelvin:6500,strength:1",
        ),
        ("tone", "linear"),
        ("yaw", "0"),
        ("pitch", "0"),
        ("samples", "32"),
    ]);
    let picture = tile(0.5, 1., 0., &settings)
        .shoot([16; 2], &settings, &go)
        .unwrap()
        .unwrap();
    // The mirror of a rough surface adds a little.
    let middle = picture.pixels[3 * (8 * 16 + 8) + 1];
    assert!((184..=198).contains(&middle), "{middle}");
}
#[test]
fn work_can_be_followed_and_stopped() {
    let settings = settings(&[("samples", "1024")]);
    let stop = |done: Option<f32>| done.is_none_or(|d| d == 0.);
    let picture = tile(0.5, 0.5, 0., &settings).shoot([64; 2], &settings, &stop);
    assert!(picture.unwrap().is_none());
    let last = std::sync::Mutex::new(-1.);
    let hear = |done: Option<f32>| {
        if let Some(done) = done {
            let mut last = last.lock().unwrap();
            assert!(done > *last);
            *last = done;
        }
        true
    };
    tile(0.5, 0.5, 0., &settings)
        .shoot([64; 2], &settings, &hear)
        .unwrap()
        .unwrap();
    assert_eq!(last.into_inner().unwrap(), 1.);
}
#[test]
fn a_tile_goes_on_without_a_joint() {
    // Rays that start over other tiles meet the same relief.
    let text = "graph Wavy()\nout height = noise(7,4)\nout normal = normal(height,.02)\nout ao = 1\nout base_color = blend(rgb(0,0,0),rgb(1,1,1),height)\nout roughness = .5\nout metallic = 0";
    let mut session = Session::default();
    session.apply(text).unwrap();
    let relief = Relief {
        depth: 0.1,
        ..Relief::default()
    };
    for standing in [false, true] {
        let maps = session.packed([64; 2]).unwrap().remove(0);
        let run = session.evaluate(&["height"], 64, 64).unwrap();
        let height = run.get("height").unwrap();
        let scene = Scene::of_field(maps, height, relief, [2., 1.], standing, 64, 1.5);
        for i in 0..400 {
            let mut dice = Dice::new(5, i);
            let ([a, b], [c, d]) = (dice.pair(), dice.pair());
            let turn = |[x, y, z]: V| if standing { [x, -z, y] } else { [x, y, z] };
            let from = turn([2. * a - 1., 0.5, b - 0.5]);
            let way = unit(turn([2. * c - 1., -0.3, 2. * d - 1.]));
            let hit = scene
                .first(from, way, 100.)
                .expect("a ground without holes");
            let far = add(from, turn([-6., 0., 3.]));
            let other = scene.first(far, way, 100.).unwrap();
            assert!(
                (hit.far - other.far).abs() < 2e-3,
                "{} {}",
                hit.far,
                other.far
            );
            let [p, q] = [(&hit, from), (&other, far)].map(|(h, f)| scene.place(h, f, way));
            assert!(
                dot(p.normal, q.normal) > 0.98 && (p.spot.base[0] - q.spot.base[0]).abs() < 0.02
            );
            assert!(dot(p.flat, way) < 0. && p.outside);
            assert_eq!(scene.passes(from, way, 100.), 0.);
        }
    }
}
#[test]
fn a_part_fills_the_picture() {
    let model = Arc::new(Model::new(&Mesh::block(), 1, Sets::Auto).unwrap());
    let look = |pairs: &[(&str, &str)]| {
        let gray = || Maps::plain([0.5; 3], 0.5);
        let maps = (0..model.sets().len().max(1)).map(|_| gray()).collect();
        let settings = settings(&[&[("samples", "2"), ("denoise", "off")], pairs].concat());
        let studio = Studio::model(Arc::clone(&model), maps, crate::Volume::default()).unwrap();
        studio
            .shoot([12, 8], &settings, &go)
            .map(|p| p.unwrap().used)
    };
    let distance = |used: &str| -> f32 {
        let at = used.split("distance=").nth(1).unwrap();
        at.split(' ').next().unwrap().parse().unwrap()
    };
    let whole = look(&[]).unwrap();
    let slot = model.slots()[1].clone();
    let part = look(&[("frame", &slot)]).unwrap();
    assert!(distance(&part) < distance(&whole), "{part} {whole}");
    assert!((distance(&look(&[("zoom", "2")]).unwrap()) * 2. / distance(&whole) - 1.).abs() < 0.01);
    assert!(look(&[("frame", "Nothing")]).is_err());
    assert!(look(&[("sky", "none"), ("lamps", "off")]).is_err());
}
