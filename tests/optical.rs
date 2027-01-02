//! Clear coat, sheen and light through a body: seen in every view where a map asks for them,
//! and nowhere else.
use matdesk::{
    Light, Session, Volume,
    export::{self, OPTIONAL_MAPS},
    inspect::{Material, View},
    render::{Settings, Studio},
};

const TILE: &str = "matdesk 1\ngraph Probe()\nsurface(width=.1,height=.1,depth=.002)\nh=noise(3,6)\nout height=h\nout normal=normal(h,$surface.scale)\nout base_color=rgb(.4,.2,.1)\nout ao=1\nout roughness=.6\nout metallic=0\n";

fn session(more: &str) -> Session {
    let mut s = Session::default();
    s.apply(&format!("{TILE}{more}")).unwrap();
    s
}
/// The sphere and the flat preview.
fn looks(more: &str, light: Light) -> [Vec<u8>; 2] {
    let mut s = session(more);
    let (maps, volume) = (s.maps(), s.volume());
    let run = s.evaluate_outputs(&maps, 64, 64).unwrap();
    let sphere = Material::new(&run)
        .unwrap()
        .with_volume(volume)
        .with_light(light)
        .render(View::Sphere, 64, View::Sphere.camera())
        .unwrap();
    let flat = export::Material::new(&run)
        .unwrap()
        .with_volume(volume)
        .with_light(light)
        .preview()
        .bytes;
    [sphere, flat]
}
fn last(more: &str) -> Vec<u8> {
    let mut s = session(more);
    let (volume, relief) = (s.volume(), s.relief());
    let mut settings = Settings::default();
    for (key, value) in [("samples", "8"), ("denoise", "off"), ("backdrop", "off")] {
        settings.set(key, value, |_| unreachable!()).unwrap();
    }
    let packed = s.packed([64; 2]).unwrap().remove(0);
    let run = s.evaluate(&["height"], 64, 64).unwrap();
    let studio = Studio::tile(packed, &run, relief, None, volume, &settings).unwrap();
    let last = studio.shoot([32; 2], &settings, &|_| true).unwrap();
    last.unwrap().pixels
}
fn bright(picture: &[u8]) -> f64 {
    picture.iter().map(|x| f64::from(*x)).sum::<f64>() / picture.len() as f64
}

#[test]
fn zero_changes_nothing_and_one_does() {
    let plain = looks("", Light::Front);
    let final_plain = last("");
    let none = "out coat_weight=0\nout sheen_weight=0\nout subsurface=0\nout film_weight=0";
    assert_eq!(final_plain, last(none));
    for map in ["coat_weight", "sheen_weight", "subsurface", "film_weight"] {
        assert_ne!(final_plain, last(&format!("out {map}=1")), "{map}");
    }
    for map in ["coat_weight", "sheen_weight", "film_weight"] {
        assert_eq!(plain, looks(&format!("out {map}=0"), Light::Front), "{map}");
        let on = looks(&format!("out {map}=1"), Light::Front);
        for (a, b) in plain.iter().zip(&on) {
            assert_ne!(a, b, "{map}");
        }
    }
    let rough = |r: f32| {
        looks(
            &format!("out coat_weight=1\nout coat_roughness={r}"),
            Light::Front,
        )
    };
    assert_ne!(rough(0.05), rough(0.6));
    let film = |more: &str| looks(&format!("out film_weight=1\n{more}"), Light::Front);
    assert_ne!(
        film("out film_thickness=.2"),
        film("out film_thickness=.32")
    );
    let leaning = "out film_normal=normal_decode(rgb(.7,.5,.9))";
    assert_ne!(film(""), film(leaning));
    let red = "out sheen_weight=1\nout sheen_color=rgb(1,0,0)";
    assert_ne!(
        looks(red, Light::Front),
        looks("out sheen_weight=1", Light::Front)
    );
}
#[test]
fn light_comes_through_from_behind() {
    let (plain, glow) = ("", "out subsurface=1");
    let front = [plain, glow].map(|t| looks(t, Light::Front));
    // The quick views have no light behind, so old pictures stay.
    assert_eq!(front[0], front[1]);
    let [dark, lit] = [plain, glow].map(|t| bright(&looks(t, Light::Behind)[1]));
    assert!(lit > 1.3 * dark, "{dark} {lit}");
    let thick = TILE.replace("depth=.002", "depth=.002,thickness=.02,scatter=.002");
    let mut s = Session::default();
    s.apply(&format!("{thick}out subsurface=1")).unwrap();
    assert_eq!(
        s.volume(),
        Volume {
            thickness: 0.02,
            scatter: 0.002,
            ..Volume::default()
        }
    );
    let maps = s.maps();
    let volume = s.volume();
    let run = s.evaluate_outputs(&maps, 64, 64).unwrap();
    let material = export::Material::new(&run).unwrap().with_volume(volume);
    assert!(bright(&material.backlit().bytes) < 0.9 * lit);
}
#[test]
fn layers_are_files_of_their_own_and_change_no_other() {
    let files = |more: &str| {
        let mut s = session(more);
        let maps = s.maps();
        let run = s.evaluate_outputs(&maps, 32, 32).unwrap();
        let material = export::Material::new(&run).unwrap();
        let images = material.images().map(|(n, i)| (n, i.bytes));
        images.filter(|(n, _)| *n != "preview").collect::<Vec<_>>()
    };
    let plain = files("");
    let all = "out coat_weight=1\nout coat_roughness=.1\nout sheen_weight=.5\nout sheen_roughness=.4\nout sheen_color=rgb(1,.5,.2)\nout film_weight=.5\nout film_thickness=.3\nout film_normal=normal(0,1)";
    let more = files(all);
    assert_eq!(more[..6], plain[..]);
    let names: Vec<_> = more[6..].iter().map(|(n, _)| *n).collect();
    assert_eq!(names, OPTIONAL_MAPS[6..]);
}
#[test]
fn a_fabric_turned_around_shows_its_other_side() {
    let mut s = Session::default();
    s.apply(
        "graph K()\nx=u()*6\ny=v()*8\nout front=knit_loops(x,y)\nout back=knit_loops(x,y,purl=1)\nout across=knit_loops(x,y,output=across)\nout along=knit_loops(x,y,output=along)\nout row=knit_loops(x,y,output=row)",
    )
    .unwrap();
    let names = ["front", "back", "across", "along", "row"];
    let run = s.evaluate(&names, 180, 160).unwrap();
    let [front, back, across, along, row] = names.map(|n| run.get(n).unwrap().pixels().to_vec());
    // Legs of two columns beside each other mirror, and every stitch is like the next.
    for y in 0..160 {
        for x in 0..150 {
            let i = y * 180 + x;
            assert!((front[i] - front[i + 30]).abs() < 2e-3);
            assert!((front[i] - front[y * 180 + 179 - x]).abs() < 2e-3);
        }
    }
    assert!(
        front
            .iter()
            .zip(&back)
            .filter(|(a, b)| (*a - *b).abs() > 0.1)
            .count()
            > 10_000
    );
    assert!(across.iter().all(|x| x.abs() <= 1.));
    assert!(along.iter().all(|x| (-2. ..8.).contains(x)));
    assert!(
        row.iter()
            .all(|x| x.fract() == 0. && (-2. ..=9.).contains(x))
    );
}
#[test]
fn set_stones_hold_one_stone_each() {
    let mut s = Session::default();
    s.apply("graph S()\na=@SetStones(count=900,large=.12,small=.03)\nout mask=a.mask\nout tone=a.tone\nout id=a.id")
        .unwrap();
    for size in [256_usize, 512] {
        let run = s
            .evaluate(&["mask", "tone"], size as u32, size as u32)
            .unwrap();
        let [mask, tone] = ["mask", "tone"].map(|n| run.get(n).unwrap().pixels().to_vec());
        // From stone to another stone the way leads through the binder or over a shared edge,
        // so a tone never lies inside another: no stone has the same one on both its sides.
        let mut rings = 0;
        for y in 0..size {
            let row = &tone[y * size..(y + 1) * size];
            let full = &mask[y * size..(y + 1) * size];
            let runs: Vec<(f32, bool)> =
                row.iter().zip(full).map(|(t, m)| (*t, *m > 0.99)).collect();
            let mut list = runs.chunk_by(|a, b| a == b).collect::<Vec<_>>();
            list.retain(|r| r[0].1);
            rings += list
                .windows(3)
                .filter(|w| w[0][0].0 == w[2][0].0 && w[0][0].0 != w[1][0].0)
                .count();
        }
        assert!(rings < size / 50, "{size}: {rings}");
    }
}
