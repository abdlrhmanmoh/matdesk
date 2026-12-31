//! Everything bundled and every material tiles: the step across the seam is no larger than
//! the steps inside the picture.
use matdesk::Session;
use matdesk::discovery::nodes;
use std::fs;
use std::path::{Path, PathBuf};

const SIZE: [u32; 2] = [150, 100];
const MAPS: [&str; 6] = [
    "base_color",
    "height",
    "normal",
    "roughness",
    "ao",
    "metallic",
];

/// The seam against the inside, for columns and then for rows: the mean step across the seam
/// divided by the largest mean step between neighboring lines.
fn ratios(pixels: &[f32], [w, h]: [u32; 2]) -> [f32; 2] {
    let [w, h] = [w as usize, h as usize];
    let ratio = |lines: usize, length: usize, at: &dyn Fn(usize, usize) -> f32| {
        let step = |line: usize| {
            (0..length)
                .map(|k| (at(line, k) - at((line + 1) % lines, k)).abs())
                .sum::<f32>()
                / length as f32
        };
        let inside = (0..lines - 1).map(step).fold(0., f32::max);
        // Steps below a level of an 8-bit picture cannot be seen.
        step(lines - 1) / inside.max(1. / 255.)
    };
    [
        ratio(w, h, &|x, y| pixels[y * w + x]),
        ratio(h, w, &|y, x| pixels[y * w + x]),
    ]
}

/// Names of the outputs that do not tile, with their worst ratio.
fn seams(s: &mut Session, names: &[&str], size: [u32; 2]) -> Vec<(String, f32)> {
    let mut out = Vec::new();
    for name in names {
        let run = s.evaluate(&[*name], size[0], size[1]).unwrap();
        let channels: Vec<Vec<f32>> = if let Some(g) = run.get(name) {
            vec![g.pixels().to_vec()]
        } else {
            let field = run.color(name).or(run.normal(name)).unwrap();
            (0..3)
                .map(|c| field.pixels().iter().map(|p| p[c]).collect())
                .collect()
        };
        let worst = channels
            .iter()
            .flat_map(|c| ratios(c, size))
            .fold(0., f32::max);
        out.push((name.to_string(), worst));
    }
    out
}

#[test]
fn bundled_graphs_tile_at_any_seed_and_count() {
    for entry in nodes("@") {
        // Those for models fill a layout, which has no other side to meet.
        if entry.inputs.iter().any(|i| i.kind == "model") {
            continue;
        }
        let pieces = entry.inputs.iter().any(|i| i.name == "id");
        let sockets: Vec<_> = (entry.inputs.iter())
            .filter(|i| i.default.is_none())
            .map(|i| match i.name {
                "id" | "px" | "py" | "edge" => format!("{0}=p.{0}", i.name),
                n if i.kind == "color" => format!("{n}=rgb(.6,.3,.1)"),
                _ if i.kind == "path" => "line=path(0,1,0,.5,.3,.3,.7,.7,1,.5)".into(),
                n => format!("{n}=fractal(7,4)"),
            })
            .collect();
        let whole = |v: f64| {
            (entry.inputs.iter())
                .filter(|i| i.kind == "integer")
                .filter(|i| i.range.is_none_or(|r| r.contains(v)))
                .map(|i| format!("{}={v}", i.name))
                .collect::<Vec<_>>()
        };
        for extra in [vec![], whole(3.), whole(7.)] {
            let args: Vec<_> = sockets.iter().cloned().chain(extra).collect();
            let args = args.join(",");
            let mut s = Session::default();
            s.apply(&format!(
                "p=@Tiles(columns=5,rows=4); a=@{}({args})",
                entry.name
            ))
            .unwrap();
            let ports: Vec<_> = (entry.output.split(", "))
                .map(|p| p.split(':').next().unwrap())
                // Numbers per piece jump wherever pieces meet, and so do fields made from them.
                .filter(|p| {
                    *p == "height"
                        || !(pieces
                            || [
                                "id", "row", "column", "header", "center_u", "center_v", "shallow",
                                "corner", "broken",
                            ]
                            .contains(p))
                })
                .map(|p| format!("a.{p}"))
                .collect();
            let ports: Vec<_> = ports.iter().map(String::as_str).collect();
            for (port, worst) in seams(&mut s, &ports, SIZE) {
                assert!(worst < 1.5, "@{}({args}).{port} {worst}", entry.name);
            }
        }
    }
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, out);
        } else if path.extension().is_some_and(|x| x == "matdesk") {
            out.push(path);
        }
    }
}

#[test]
fn materials_tile() {
    let mut all = Vec::new();
    files(Path::new("examples"), &mut all);
    let mut checked = 0;
    for path in all {
        // These show a ramp, a free rotation and two noises side by side on purpose.
        let lesson = ["shaping", "transforms", "noise_comparison"];
        if lesson.contains(&path.file_stem().unwrap().to_str().unwrap()) {
            continue;
        }
        let mut s = Session::default();
        if s.load(&path).is_err() || s.model().is_some() {
            continue;
        }
        let maps: Vec<_> = (MAPS.into_iter())
            .filter(|m| s.evaluate(&[*m], 8, 8).is_ok())
            .collect();
        if maps.len() < MAPS.len() {
            continue;
        }
        checked += 1;
        for (map, mut worst) in seams(&mut s, &maps, SIZE) {
            if worst >= 1.5 {
                // A joint on the border that is narrower than these pixels looks like a cut.
                // Enough pixels resolve it, while a real cut stays one step wide at any size.
                worst = seams(&mut s, &[&map], SIZE.map(|n| n * 6))[0].1;
            }
            assert!(worst < 1.5, "{} {map} {worst}", path.display());
        }
    }
    assert!(checked > 20, "{checked}");
}
