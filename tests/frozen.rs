//! Published operations and shared graphs keep their results. `frozen/results.txt` holds
//! samples of each one. A row, once there, is a promise to every saved material: ship a
//! different look under a new name instead of changing the row.
//!
//! `MATDESK_FREEZE=1 cargo test --test frozen` appends rows for new names only.
use matdesk::{
    Run, Session,
    discovery::{Entry, Origin, inspect, nodes},
};
use std::{collections::BTreeMap, fmt::Write as _, fs, sync::LazyLock};

const RESULTS: &str = "tests/frozen/results.txt";
/// Every bit of the same results. They hold on every system and processor.
const EXACT: &str = "tests/frozen/exact.txt";
const PARAMETERS: &str = "tests/frozen/parameters.txt";
const SHARED: &str = "tests/frozen/shared.matdesk";
const SIZE: [u32; 2] = [96, 72];
/// Every twelfth texel per axis, and the mean of all of them for the rest.
const STEP: usize = 12;
/// Values are thousandths.
const SLACK: i64 = 2;

fn channels(run: &Run, name: &str) -> Vec<Vec<f32>> {
    if let Some(f) = run.get(name) {
        vec![f.pixels().to_vec()]
    } else if let Some(r) = run.region(name) {
        vec![r.preview().pixels().to_vec()]
    } else {
        let f = run.color(name).or(run.normal(name)).unwrap();
        (0..3)
            .map(|c| f.pixels().iter().map(|p| p[c]).collect())
            .collect()
    }
}

/// One number for all bits of a result.
fn digest(channels: &[Vec<f32>]) -> u64 {
    let bytes = channels.iter().flatten().flat_map(|x| x.to_le_bytes());
    bytes.fold(0xcbf2_9ce4_8422_2325, |sum, byte| {
        (sum ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

fn samples(channels: &[Vec<f32>]) -> Vec<i64> {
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

/// Controls that came after the rows of their graph. Those rows keep them at the default, and
/// `SHARED` shows them at another setting.
const LATER: [&str; 3] = ["ModelPaint.size", "Cloth.turn", "Cloth.crowd"];

/// Another setting within the limits of each parameter, so that every one takes part.
fn varied(entry: &Entry) -> String {
    let args: Vec<_> = entry
        .inputs
        .iter()
        .filter(|i| !LATER.contains(&format!("{}.{}", entry.name, i.name).as_str()))
        .map(|i| {
            let Some(default) = i.default else {
                return format!("{}={}", i.name, socket(i.kind));
            };
            if i.kind == "gray" || i.kind == "color" {
                return format!("{}={}", i.name, socket(i.kind));
            }
            if i.kind == "text" {
                return format!("{}=\"R2\"", i.name);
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

/// Samples and digest of every result.
static RESULTS_NOW: LazyLock<BTreeMap<String, (Vec<i64>, u64)>> = LazyLock::new(results);

fn results() -> BTreeMap<String, (Vec<i64>, u64)> {
    let mut out = BTreeMap::new();
    let mut record = |label: String, s: &mut Session, name: &str| {
        let run = s
            .evaluate(&[name], SIZE[0], SIZE[1])
            .unwrap_or_else(|e| panic!("{label}: {e}"));
        let all = channels(&run, name);
        assert!(out.insert(label, (samples(&all), digest(&all))).is_none());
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
    let now: BTreeMap<_, _> = (RESULTS_NOW.iter())
        .map(|(name, (samples, _))| (name.clone(), samples))
        .collect();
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
        let worst = old.iter().zip(new.iter()).map(|(a, b)| (a - b).abs()).max();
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

fn exact() -> BTreeMap<String, String> {
    let mut all: BTreeMap<_, _> = (RESULTS_NOW.iter())
        .map(|(name, (_, sum))| (name.clone(), *sum))
        .collect();
    // The usual sizes go through grouped steps, and this one keeps many on the way.
    let mut s = Session::default();
    s.load("examples/weathered_steel.matdesk").unwrap();
    for name in s.maps() {
        let run = s.evaluate_outputs(&[name], 320, 256).unwrap();
        all.insert(
            format!("weathered_steel {name}"),
            digest(&channels(&run, name)),
        );
    }
    (all.into_iter())
        .map(|(name, sum)| (name, format!("{sum:016x}")))
        .collect()
}

/// The same graph gives the same maps on any computer. A row that differs only on one of
/// them means that a result comes from the system or the processor.
#[test]
fn every_bit_is_the_same_everywhere() {
    let now = exact();
    if std::env::var_os("MATDESK_FREEZE").is_some() {
        let title = "All bits of a 96x72 render as one number.";
        freeze(EXACT, title, now.clone().into_iter());
    }
    let known = read(EXACT);
    let off: Vec<_> = (known.iter())
        .filter(|(name, sum)| now.get(*name) != Some(sum))
        .map(|(name, _)| name.as_str())
        .collect();
    assert!(off.is_empty(), "other bits: {}", off.join(", "));
    assert_eq!(now.len(), known.len(), "run with MATDESK_FREEZE=1");
}

/// The test above again, with one worker and without the wide instructions.
#[test]
fn neither_workers_nor_wide_instructions_change_a_bit() {
    let run = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "every_bit_is_the_same_everywhere"])
        .env("MATDESK_PLAIN", "1")
        .env("RUST_TEST_THREADS", "1")
        .env_remove("MATDESK_FREEZE")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success() && text.contains("1 passed"), "{text}");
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
