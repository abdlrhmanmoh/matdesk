//! Published operations and shared graphs keep their results. `frozen/results.txt` holds
//! samples of each one. A row, once there, is a promise to every saved material: ship a
//! different look under a new name instead of changing the row.
//!
//! `MATDESK_FREEZE=1 cargo test --test frozen` appends rows for new names only.
use matdesk::{
    Run, Session,
    discovery::{Entry, Origin, inspect, nodes},
};
use std::{collections::BTreeMap, fmt::Write as _, fs};

const RESULTS: &str = "tests/frozen/results.txt";
const PARAMETERS: &str = "tests/frozen/parameters.txt";
const SHARED: &str = "tests/frozen/shared.matdesk";
const SIZE: [u32; 2] = [96, 72];
/// Every twelfth texel per axis, and the mean of all of them for the rest.
const STEP: usize = 12;
/// Values are thousandths. Math libraries differ in the last bits, never this much.
const SLACK: i64 = 2;

fn samples(run: &Run, name: &str) -> Vec<i64> {
    let channels: Vec<Vec<f32>> = if let Some(f) = run.get(name) {
        vec![f.pixels().to_vec()]
    } else if let Some(r) = run.region(name) {
        vec![r.preview().pixels().to_vec()]
    } else {
        let f = run.color(name).or(run.normal(name)).unwrap();
        (0..3)
            .map(|c| f.pixels().iter().map(|p| p[c]).collect())
            .collect()
    };
    let unit = |x: f64| (x * 1000.).round() as i64;
    let mut out = Vec::new();
    for pixels in channels {
        let sum: f64 = pixels.iter().map(|&x| f64::from(x)).sum();
        out.push(unit(sum / pixels.len() as f64));
        for y in (STEP / 2..SIZE[1] as usize).step_by(STEP) {
            for x in (STEP / 2..SIZE[0] as usize).step_by(STEP) {
                out.push(unit(f64::from(pixels[y * SIZE[0] as usize + x])));
            }
        }
    }
    out
}

/// What feeds a field input of a bundled graph here.
fn socket(kind: &str) -> &'static str {
    match kind {
        "gray" => "noise(7,4)",
        "model" => "model(block)",
        "path" => "path(0,1,0,.5,.3,.3,.7,.7,1,.5)",
        _ => "rgb_channels(noise(7,4),u(),v())",
    }
}

/// Another setting within the limits of each parameter, so that every one takes part.
fn varied(entry: &Entry) -> String {
    let args: Vec<_> = entry
        .inputs
        .iter()
        .map(|i| {
            let Some(default) = i.default else {
                return format!("{}={}", i.name, socket(i.kind));
            };
            if i.kind == "gray" || i.kind == "color" {
                return format!("{}={}", i.name, socket(i.kind));
            }
            let default: f64 = default.parse().unwrap();
            let range = i.range.unwrap_or(matdesk::NumberRange::at_least(0.));
            let value = [
                default * 0.7 + 0.1,
                default + 1.,
                default - 1.,
                default * 0.8,
            ]
            .into_iter()
            .map(|x| if i.kind == "integer" { x.round() } else { x })
            .find(|x| *x != default && range.contains(*x))
            .unwrap();
            format!("{}={value}", i.name)
        })
        .collect();
    args.join(",")
}

fn results() -> BTreeMap<String, Vec<i64>> {
    let mut out = BTreeMap::new();
    let mut record = |label: String, s: &mut Session, name: &str| {
        let run = s
            .evaluate(&[name], SIZE[0], SIZE[1])
            .unwrap_or_else(|e| panic!("{label}: {e}"));
        assert!(out.insert(label, samples(&run, name)).is_none());
    };
    for entry in nodes("") {
        let mut s = Session::default();
        if entry.origin == Origin::Graph {
            let fields: Vec<_> = entry
                .inputs
                .iter()
                .filter(|i| i.default.is_none())
                .map(|i| format!("{}={}", i.name, socket(i.kind)))
                .collect();
            s.apply(&format!(
                "a=@{0}({1}); b=@{0}({2})",
                entry.name,
                fields.join(","),
                varied(entry)
            ))
            .unwrap();
            for port in entry.output.split(", ") {
                let port = port.split(':').next().unwrap();
                for (instance, settings) in [("a", "default"), ("b", "varied")] {
                    let label = format!("@{}.{port} {settings}", entry.name);
                    record(label, &mut s, &format!("{instance}.{port}"));
                }
            }
            continue;
        }
        // Paths, layouts and solids show through the operation that draws them.
        let shown = match entry.output.as_str() {
            "path" => "shown=stroke(result,.05)",
            "layout" => "shown=splatter(result,0,.2+u()*.8)",
            "solid" => "shown=pile_map(pile(grid_layout(2,2),0,result,tilt=50),height,full=.5)",
            "pile" => "shown=pile_map(result,height)",
            "model" => "shown=model_map(result)",
            _ => "shown=result",
        };
        s.apply(&format!("{}\n{shown}", entry.example)).unwrap();
        record(entry.name.to_string(), &mut s, "shown");
    }
    let mut s = Session::default();
    s.load(SHARED).unwrap();
    let source = fs::read_to_string(SHARED).unwrap();
    for line in source.lines().filter_map(|l| l.strip_prefix("out ")) {
        let port = line.split(' ').next().unwrap();
        record(format!("shared {port}"), &mut s, port);
    }
    out
}

fn parameters() -> BTreeMap<String, String> {
    nodes("@")
        .flat_map(|e| {
            e.inputs
                .iter()
                .filter(|i| i.default.is_some())
                .map(move |i| {
                    let limits = i.range.map_or("any".into(), |r| r.to_string());
                    let text = format!("{} {} {limits}", i.kind, i.default.unwrap());
                    (format!("@{}.{}", e.name, i.name), text)
                })
        })
        .collect()
}

fn read(path: &str) -> BTreeMap<String, String> {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split_once(" = ").unwrap_or_else(|| panic!("{path}: {l}")))
        .map(|(name, value)| (name.into(), value.into()))
        .collect()
}

/// Add rows that are not there yet. Never touches the others.
fn freeze(path: &str, title: &str, rows: impl Iterator<Item = (String, String)>) {
    let mut known = read(path);
    for (name, value) in rows {
        known.entry(name).or_insert(value);
    }
    let mut text = format!("# {title}\n# Rows are added for new names, never edited.\n");
    for (name, value) in known {
        writeln!(text, "{name} = {value}").unwrap();
    }
    fs::write(path, text).unwrap();
}

fn join(samples: &[i64]) -> String {
    let words: Vec<_> = samples.iter().map(i64::to_string).collect();
    words.join(" ")
}

#[test]
fn published_results_never_change() {
    let now = results();
    if std::env::var_os("MATDESK_FREEZE").is_some() {
        let title = "Mean and samples in thousandths, from a 96x72 render.";
        let rows = now.iter().map(|(k, v)| (k.clone(), join(v)));
        freeze(RESULTS, title, rows);
    }
    let frozen = read(RESULTS);
    let mut problems = Vec::new();
    for (name, text) in &frozen {
        let Some(new) = now.get(name) else {
            problems.push(format!("{name} is gone"));
            continue;
        };
        let old: Vec<i64> = text.split(' ').map(|x| x.parse().unwrap()).collect();
        let worst = old.iter().zip(new).map(|(a, b)| (a - b).abs()).max();
        if old.len() != new.len() || worst > Some(SLACK) {
            problems.push(format!("{name} changed by up to {}/1000", worst.unwrap()));
        }
    }
    for name in now.keys().filter(|name| !frozen.contains_key(*name)) {
        problems.push(format!(
            "{name} is not frozen yet; run with MATDESK_FREEZE=1"
        ));
    }
    assert!(
        problems.is_empty(),
        "Saved materials rely on these. Restore them and ship the new look under a new \
         name:\n{}",
        problems.join("\n")
    );
}

/// A control may be added or get wider limits. Its default and type stay.
#[test]
fn published_controls_keep_type_default_and_limits() {
    let now = parameters();
    if std::env::var_os("MATDESK_FREEZE").is_some() {
        let title = "Type, default and limits of every control of a bundled graph.";
        freeze(PARAMETERS, title, now.clone().into_iter());
    }
    let frozen = read(PARAMETERS);
    for (name, old) in &frozen {
        let (graph, key) = name.split_once('.').unwrap();
        let entry = inspect(graph).unwrap_or_else(|| panic!("{graph} is gone"));
        let input = entry
            .inputs
            .iter()
            .find(|i| i.name == key)
            .unwrap_or_else(|| panic!("{name} is gone"));
        let mut words = old.splitn(3, ' ');
        assert_eq!(words.next(), Some(input.kind), "{name} changed type");
        assert_eq!(words.next(), input.default, "{name} changed default");
        let limits = words.next().unwrap();
        let Some(range) = input.range.filter(|r| r.to_string() != limits) else {
            continue;
        };
        let (low, high) = limits
            .split_once("..=")
            .unwrap_or_else(|| panic!("{name}: {limits} got limits"));
        for end in [low, high] {
            let end = end.parse().unwrap();
            assert!(range.contains(end), "{name}: {limits} got narrower");
        }
    }
    for name in now.keys() {
        assert!(frozen.contains_key(name), "{name} is not frozen yet");
    }
}
