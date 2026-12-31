//! One graph, set up once, on any model.
use matdesk::Session;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("matdesk-choice-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        let folder = Self(path);
        folder.write("small.obj", &boxed(1., ["Metal", "Wood"]));
        folder.write("large.obj", &boxed(4., ["Steel", "Oak"]));
        folder.write("plain.obj", &boxed(1., ["Skin", "Skin"]));
        folder.write("paint.matdesk", PAINT);
        folder
    }
    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }
    fn path(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().into()
    }
    fn load(&self, graph: &str, key: &str, model: &str) -> Result<Session, String> {
        let mut session = Session::default();
        let set = [(key.into(), self.path(model))];
        session
            .load_with_parameters(self.0.join(graph), &set)
            .map_err(|e| e.to_string())?;
        Ok(session)
    }
    fn run(&self, args: &[&str]) -> (bool, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.success(), String::from_utf8(text).unwrap())
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

const PAINT: &str = "matdesk 1
graph Paint(m: model, tone: number 0..1 = .3, size: number 0.. = 0)
metal = model_part(m,\"Metal\")
wood = model_part(m,\"Wood\")
out base_color = blend(srgb(90,60,30),srgb(40,80,140),metal)
out height = on_model(noise(7,9),m,$size)*$tone + metal*.5
out normal = model_normal(height,m,0,share=.01,of=$size)
out ao = model_ao(m,0,rays=8)
out roughness = .5+wood*.3
out metallic = metal
";

/// A cube with a side of so many meters. Three of its sides have the first slot.
fn boxed(side: f32, slots: [&str; 2]) -> String {
    let mut out = String::from("o Box\n");
    for corner in 0..8 {
        let at = |bit: i32| side * (corner >> bit & 1) as f32;
        out += &format!("v {} {} {}\n", at(0), at(1), at(2));
    }
    let faces = [
        [1, 3, 4, 2],
        [5, 6, 8, 7],
        [1, 2, 6, 5],
        [3, 7, 8, 4],
        [1, 5, 7, 3],
        [2, 4, 8, 6],
    ];
    for (i, corners) in faces.iter().enumerate() {
        let (x, y) = ((i % 3) as f32 / 3. + 0.02, (i / 3) as f32 / 2. + 0.02);
        for [a, b] in [[0., 0.], [0.28, 0.], [0.28, 0.28], [0., 0.28]] {
            out += &format!("vt {} {}\n", x + a, y + b);
        }
        out += &format!("usemtl {}\nf", slots[i / 3]);
        for (k, corner) in corners.iter().enumerate() {
            out += &format!(" {corner}/{}", 4 * i + k + 1);
        }
        out += "\n";
    }
    out
}

fn bits(session: &mut Session, name: &str) -> Vec<u32> {
    let run = session.evaluate_outputs(&[name], 96, 96).unwrap();
    match run.get(name) {
        Some(gray) => gray.pixels().iter().map(|x| x.to_bits()).collect(),
        None => {
            let field = run.color(name).or(run.normal(name)).unwrap();
            let pixels = field.pixels().iter();
            pixels.flat_map(|p| p.map(f32::to_bits)).collect()
        }
    }
}

#[test]
fn a_model_from_outside_gives_what_a_file_around_the_graph_gives() {
    let folder = Folder::new("same");
    folder.write(
        "around.matdesk",
        "import \"paint.matdesk\"\nm = model(\"small.obj\")\np = @Paint(m=m)\nout height = p.height\nout normal = p.normal\nout metallic = p.metallic\n",
    );
    let mut around = Session::default();
    around.load(folder.0.join("around.matdesk")).unwrap();
    // By the name in the header, by `model`, and in place of a model that the text names.
    let named = PAINT
        .replace("m: model, ", "")
        .replace("metal =", "m = model(\"gone.obj\",parts=\"Lid\")\nmetal =");
    folder.write("named.matdesk", &named);
    for (graph, key) in [("paint", "m"), ("paint", "model"), ("named", "model")] {
        let graph = format!("{graph}.matdesk");
        let mut chosen = folder.load(&graph, key, "small.obj").unwrap();
        for map in ["height", "normal", "metallic"] {
            assert!(
                bits(&mut chosen, map) == bits(&mut around, map),
                "{graph} {key} {map}"
            );
        }
    }
    // Inside another graph the text of the inner one counts as well.
    folder.write(
        "outer.matdesk",
        "import \"named.matdesk\"\np = @Paint()\nout height = p.height\n",
    );
    let mut outer = folder.load("outer.matdesk", "model", "small.obj").unwrap();
    assert!(bits(&mut outer, "height") == bits(&mut around, "height"));
}

#[test]
fn names_can_differ_and_every_missing_one_is_told() {
    let folder = Folder::new("names");
    let mut own = folder.load("paint.matdesk", "m", "small.obj").unwrap();
    let Err(e) = folder
        .load("paint.matdesk", "m", "large.obj")
        .unwrap()
        .evaluate(&["base_color", "roughness"], 32, 32)
        .map(drop)
    else {
        panic!("Metal is not there");
    };
    let e = e.to_string();
    for part in ["\"Metal\"", "\"Wood\"", "Slots: Steel, Oak", "Metal=Steel"] {
        assert!(e.contains(part), "{e}");
    }
    let mut renamed = folder
        .load("paint.matdesk", "m", "large.obj,Metal=steel, wood = Oak")
        .unwrap();
    // The same box four times as large: everything fits it.
    for map in ["base_color", "roughness", "metallic", "height"] {
        assert!(bits(&mut renamed, map) == bits(&mut own, map), "{map}");
    }
    let mut both = folder
        .load("paint.matdesk", "m", "large.obj,Metal=Steel+Oak,Wood=")
        .unwrap();
    assert!(
        bits(&mut both, "metallic")
            .iter()
            .all(|x| *x == 1f32.to_bits())
    );
    let run = both.evaluate(&["roughness"], 32, 32).unwrap();
    assert_eq!(run.warnings().len(), 0, "what was said is no mistake");
    for (choice, part) in [
        ("large.obj,Metal=Tin", "no part \"Tin\""),
        ("large.obj,Metal", "settings such as"),
        ("large.obj,A=Oak,a=Oak", "once"),
        (
            "none.obj",
            "no such file; it has large.obj, plain.obj, small.obj",
        ),
        ("large.obj,uv=3", "one UV map"),
        ("paint.matdesk", "expected a .glb, .gltf or .obj"),
    ] {
        let e = folder.load("paint.matdesk", "m", choice).map(drop);
        let e = e.unwrap_err();
        assert!(e.contains(part), "{choice}: {e}");
    }
    folder.write("tile.matdesk", "out height = noise(7,4)\n");
    let e = folder.load("tile.matdesk", "model", "small.obj").map(drop);
    assert!(e.unwrap_err().contains("reads no model"));
    let mut open = Session::default();
    open.load(folder.0.join("paint.matdesk")).unwrap();
    assert_eq!(open.wants_model(), Some("m"));
    let e = open.evaluate(&["height"], 32, 32).map(drop).unwrap_err();
    assert!(e.to_string().contains("set m=FILE.glb"), "{e}");
}

#[test]
fn a_size_in_meters_does_not_grow_with_the_model() {
    let folder = Folder::new("size");
    let at = |model: &str, size: &str| {
        let mut session = Session::default();
        let set = [("m", folder.path(model)), ("size", size.into())];
        let set = set.map(|(k, v)| (k.to_owned(), v));
        session
            .load_with_parameters(folder.0.join("paint.matdesk"), &set)
            .unwrap();
        bits(&mut session, "normal")
    };
    let large = "large.obj,Metal=Steel,Wood=Oak";
    assert!(at("small.obj", "0") == at(large, "0"));
    assert!(at("small.obj", "1") == at("small.obj", "0"));
    assert!(at(large, "1") != at(large, "0"));
}

#[test]
fn a_folder_holds_the_choice_too() {
    let folder = Folder::new("held");
    let inner = folder.0.join("inner");
    fs::create_dir(&inner).unwrap();
    fs::write(inner.join("paint.matdesk"), PAINT).unwrap();
    fs::write(inner.join("cup.obj"), boxed(1., ["Metal", "Wood"])).unwrap();
    let load = |model: &str| {
        let set = [("m".to_owned(), model.to_owned())];
        Session::default()
            .load_within(&inner, "paint.matdesk", None, &set)
            .map_err(|e| e.to_string())
    };
    let files = load("cup.obj").unwrap();
    assert!(files.iter().any(|f| f.ends_with("cup.obj")), "{files:?}");
    for outside in ["../small.obj", &folder.path("small.obj"), "none.obj"] {
        assert!(load(outside).is_err(), "{outside}");
    }
    assert!(!load("../small.obj").unwrap_err().contains("large.obj"));
}

#[test]
fn many_models_get_a_folder_each_and_one_that_fails_stops_nobody() {
    let folder = Folder::new("many");
    let large = "large.obj,Metal=Steel,Wood=Oak";
    let models = ["small.obj", "plain.obj", large];
    let args = ["paint.matdesk", "--pbr", "64", "64", "maps", "--on"];
    let (good, text) = folder.run(&[&args[..], &models].concat());
    assert!(!good, "one failed");
    assert!(
        text.contains("plain: ") && text.contains("Slots: Skin"),
        "{text}"
    );
    assert!(text.contains("1 of 3 models failed: plain"), "{text}");
    let maps = folder.0.join("maps");
    let read = |name: &str| fs::read(maps.join(name)).unwrap();
    assert!(!maps.join("plain").exists());
    assert!(read("small/base_color.png") == read("large/base_color.png"));
    let manifest = String::from_utf8(read("large/material.json")).unwrap();
    assert!(
        manifest.contains(&format!("\"chosen\":\"{large}\"")),
        "{manifest}"
    );
    // The same maps as for the model alone.
    let set = format!("m={large}");
    let alone = ["paint.matdesk", "--pbr", "64", "64", "alone", "--set", &set];
    assert!(folder.run(&alone).0);
    for map in ["normal.png", "height.png", "preview.png"] {
        let alone = fs::read(folder.0.join("alone").join(map)).unwrap();
        assert!(read(&format!("large/{map}")) == alone, "{map}");
    }

    let view = [
        "--on",
        "small.obj",
        large,
        "--view",
        "model",
        "80",
        "all.png",
        "20",
        "20",
        "1",
    ];
    let (good, text) = folder.run(&[&["paint.matdesk"][..], &view[2 - 2..]].concat());
    assert!(
        good && Path::new(&folder.path("all.png")).is_file(),
        "{text}"
    );
    for (args, part) in [
        (
            &["--on", "small.obj", "height", "32", "32", "a.png"][..],
            "--pbr and --view model",
        ),
        (
            &["--pbr", "32", "32", "x", "--on", "small.obj", "small.obj"],
            "two models",
        ),
        (&["--pbr", "32", "32", "x", "--on"], "--on expects models"),
    ] {
        let (good, text) = folder.run(&[&["paint.matdesk"][..], args].concat());
        assert!(!good && text.contains(part), "{text}");
    }
}
