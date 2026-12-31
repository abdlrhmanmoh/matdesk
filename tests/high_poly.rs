//! A model that takes the shape of a dense one.
use matdesk::{EngineConfig, Session};
use std::{fs, path::PathBuf};

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("matdesk-high-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).unwrap();
    }
    fn session(&self, graph: &str) -> Result<Session, String> {
        self.write("try.matdesk", graph);
        let mut session = Session::default();
        let path = self.0.join("try.matdesk");
        session.load(path).map_err(|e| e.to_string())?;
        Ok(session)
    }
    fn gray(&self, graph: &str, name: &str) -> Vec<f32> {
        let mut session = self.session(graph).unwrap();
        let run = session.evaluate_outputs(&[name], SIDE, SIDE).unwrap();
        run.get(name).unwrap().pixels().to_vec()
    }
    fn normal(&self, graph: &str, name: &str) -> Vec<[f32; 3]> {
        let mut session = self.session(graph).unwrap();
        let run = session.evaluate_outputs(&[name], SIDE, SIDE).unwrap();
        run.normal(name).unwrap().pixels().to_vec()
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

const SIDE: u32 = 64;
/// The texel around a place in the layout, where v runs up.
fn at(u: f32, v: f32) -> usize {
    let [x, y] = [u, 1. - v].map(|t| (t * SIDE as f32) as usize);
    y * SIDE as usize + x
}

/// Squares that look up: name, the lower corner, the length of a side and the height.
fn squares(list: &[(&str, [f32; 2], f32, f32)]) -> String {
    let mut out = String::new();
    for (i, (name, [x, y], side, z)) in list.iter().enumerate() {
        out += &format!("o {name}\n");
        for [a, b] in [[0., 0.], [1., 0.], [1., 1.], [0., 1.]] {
            let [x, y] = [x + a * side, y + b * side];
            out += &format!("v {x} {y} {z}\nvt {x} {y}\n");
        }
        let c = |k: usize| format!("{0}/{0}", 4 * i + k);
        out += &format!("f {} {} {} {}\n", c(1), c(2), c(3), c(4));
    }
    out
}
/// A meter of ground, and one with a raised square in the middle and a hole near a corner.
fn pair(folder: &Folder) {
    folder.write("low.obj", &squares(&[("Plate_low", [0., 0.], 1., 0.)]));
    let mut parts = Vec::new();
    for y in 0..8 {
        for x in 0..8 {
            let z = match (x, y) {
                (3..=4, 3..=4) => 0.04,
                (6, 6) => continue,
                _ => 0.,
            };
            parts.push(("Plate_high", [x as f32 / 8., y as f32 / 8.], 0.125, z));
        }
    }
    // Another part just above, which is not the business of the plate.
    let mut whole = squares(&parts);
    let lid = squares(&[("Lid_high", [0., 0.], 0.25, 0.03)]);
    let first = 4 * parts.len();
    for line in lid.lines() {
        whole += &match line.strip_prefix("f ") {
            Some(_) => {
                let c = |k: usize| format!("{0}/{0}", first + k);
                format!("f {} {} {} {}\n", c(1), c(2), c(3), c(4))
            }
            None => format!("{line}\n"),
        };
    }
    folder.write("high.obj", &whole);
    folder.write(
        "both.obj",
        &squares(&[
            ("Plate_low", [0., 0.], 1., 0.),
            ("Lid_low", [2., 0.], 0.25, 0.03),
        ]),
    );
}
const OPEN: &str = "m=model(\"both.obj\",high=\"high.obj\",parts=\"Plate_low\"";

#[test]
fn height_is_in_meters_and_parts_look_at_their_namesakes() {
    let folder = Folder::new("names");
    pair(&folder);
    let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-3, "{a} is not {b}");
    let own = folder.gray(
        &format!("{OPEN},distance=.06); a=model_relief(m,range=.08)"),
        "a",
    );
    near(own[at(0.5, 0.5)], 0.75);
    near(own[at(0.7, 0.3)], 0.5);
    // Below the lid.
    near(own[at(0.1, 0.1)], 0.5);
    let all = folder.gray(
        &format!("{OPEN},distance=.06,pairs=all); a=model_relief(m,range=.08)"),
        "a",
    );
    near(all[at(0.5, 0.5)], 0.75);
    near(all[at(0.1, 0.1)], 0.5 + 0.5 * 0.03 / 0.08);
}

#[test]
fn a_hole_is_marked_and_filled_from_beside_it() {
    let folder = Folder::new("hole");
    pair(&folder);
    let graph = format!("{OPEN}); a=model_relief(m,missed); b=model_detail(m)");
    let missed = folder.gray(&graph, "a");
    assert_eq!(missed[at(0.81, 0.81)], 1.);
    assert_eq!(missed[at(0.5, 0.5)], 0.);
    let normal = folder.normal(&graph, "b")[at(0.81, 0.81)];
    assert!(normal[2] > 0.999, "{normal:?}");
    // And the agent hears of it, with the place.
    let warnings = folder.session(&graph).unwrap().seams(&["b"]);
    let told = warnings.iter().find(|w| w.kind == "high_poly").unwrap();
    assert!(told.message.contains("Plate_low"), "{told}");
    assert!(told.message.contains("u 0.81, v 0.81"), "{told}");
}

#[test]
fn shadow_and_edges_follow_the_dense_shape() {
    let folder = Folder::new("wear");
    pair(&folder);
    let maps = "); a=model_ao(m,.1); b=model_edges(m,.03)";
    let bare = format!("m=model(\"low.obj\"{maps}");
    let high = format!("{OPEN}{maps}");
    let beside = at(0.36, 0.5);
    assert_eq!(folder.gray(&bare, "a")[beside], 1.);
    let shade = folder.gray(&high, "a")[beside];
    assert!(shade < 0.95, "{shade}");
}

#[test]
fn a_model_that_is_its_own_high_poly_gives_flat_maps() {
    let folder = Folder::new("same");
    let graph = "m=model(block,high=block); n=model_detail(m,samples=1); a=model_relief(m,range=.01); b=model_relief(m,missed)";
    for n in folder.normal(graph, "n") {
        assert!(n[2] > 0.9999, "{n:?}");
    }
    let flat = |x: &f32| (*x - 0.5).abs() < 1e-3;
    assert!(folder.gray(graph, "a").iter().all(flat));
    assert!(folder.gray(graph, "b").iter().all(|x| *x == 0.));
}

#[test]
fn any_number_of_workers_gives_the_same_bits() {
    let folder = Folder::new("workers");
    for part in ["low", "high"] {
        let name = format!("junction_box_{part}.glb");
        let from = PathBuf::from("examples/models").join(&name);
        fs::copy(from, folder.0.join(&name)).unwrap();
    }
    let graph = "m=model(\"junction_box_low.glb\",high=\"junction_box_high.glb\"); n=model_detail(m); a=model_ao(m); e=model_edges(m); h=model_relief(m)";
    let maps = |threads: usize| {
        EngineConfig::new(threads).run(|| {
            // A session of its own, so that nothing comes from before.
            let mut session = folder.session(graph).unwrap();
            let run = session
                .evaluate_outputs(&["n", "a", "e", "h"], 96, 96)
                .unwrap();
            let mut bits: Vec<u32> = Vec::new();
            for name in ["a", "e", "h"] {
                bits.extend(run.get(name).unwrap().pixels().iter().map(|x| x.to_bits()));
            }
            let normal = run.normal("n").unwrap().pixels();
            bits.extend(normal.iter().flatten().map(|x| x.to_bits()));
            bits
        })
    };
    assert!(maps(1) == maps(4));
}

#[test]
fn mistakes_are_named() {
    let folder = Folder::new("mistakes");
    pair(&folder);
    folder.write("broken.obj", "o A\nv 0 0\nf 1 2 3\n");
    let fails = |graph: &str, part: &str| {
        let result = folder.session(graph).and_then(|mut s| {
            let run = s.evaluate_outputs(&["a"], 8, 8);
            run.map(|_| ()).map_err(|e| e.to_string())
        });
        let text = result.expect_err(graph);
        assert!(text.contains(part), "{graph}: {text}");
    };
    fails("m=model(\"low.obj\"); a=model_relief(m)", "no high poly");
    fails(
        "m=model(\"low.obj\",distance=.1); a=model_ao(m)",
        "belong to a high poly",
    );
    fails(
        "m=model(\"low.obj\",high=\"high.obj\",distance=-1); a=model_ao(m)",
        "0 or more",
    );
    fails(
        "m=model(\"low.obj\",high=\"gone.obj\"); a=model_ao(m)",
        "gone.obj",
    );
    fails(
        "m=model(\"low.obj\",high=\"broken.obj\"); a=model_ao(m)",
        "broken.obj",
    );
}
