//! Checks that every operation gets from its descriptor alone, so a new one is covered
//! as soon as it is listed.
use matdesk::{
    EngineConfig, Session,
    discovery::{Entry, Input, Origin, nodes},
};

fn operations() -> impl Iterator<Item = &'static Entry> {
    nodes("").filter(|e| e.origin != Origin::Graph)
}

/// Arguments of the documented call, split at top-level commas.
fn example(entry: &Entry) -> Vec<String> {
    let call = entry.example.split_once('=').unwrap().1;
    let text = &call[call.find('(').unwrap() + 1..call.rfind(')').unwrap()];
    let (mut depth, mut args) = (0, vec![String::new()]);
    for c in text.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                args.push(String::new());
                continue;
            }
            _ => {}
        }
        args.last_mut().unwrap().push(c);
    }
    args.retain(|a| !a.trim().is_empty());
    args
}

/// The documented call with some arguments replaced; optional ones may be added by name.
fn call(entry: &Entry, replace: impl Fn(&Input) -> Option<String>) -> String {
    let mut args = example(entry);
    let named = |arg: &str| {
        let (name, value) = arg.split_once('=')?;
        entry
            .inputs
            .iter()
            .find(|i| i.name == name.trim())
            .map(|i| (i, value.to_string()))
    };
    let first_named = args.iter().position(|a| named(a).is_some());
    let positional = first_named.unwrap_or(args.len()).min(entry.inputs.len());
    let mut seen = Vec::new();
    for (i, arg) in args.iter_mut().enumerate() {
        if let Some((input, _)) = named(arg) {
            seen.push(input.name);
            if let Some(value) = replace(input) {
                *arg = format!("{}={value}", input.name);
            }
        } else if i < positional {
            seen.push(entry.inputs[i].name);
            if let Some(value) = replace(&entry.inputs[i]) {
                *arg = value;
            }
        }
    }
    for input in &entry.inputs {
        if !seen.contains(&input.name)
            && let Some(value) = replace(input)
        {
            args.push(format!("{}={value}", input.name));
        }
    }
    format!("{}({})", entry.name, args.join(","))
}

/// Exact samples, or why there are none.
fn bits(s: &mut Session, name: &str) -> Result<Vec<u32>, &'static str> {
    let run = s.evaluate(&[name], 23, 17).map_err(|e| e.root().kind())?;
    if let Some(f) = run.get(name) {
        return Ok(f.pixels().iter().map(|x| x.to_bits()).collect());
    }
    let f = run.color(name).or(run.normal(name)).unwrap();
    Ok(f.pixels().iter().flatten().map(|x| x.to_bits()).collect())
}

/// The engine evaluates a node once when its inputs are uniform. A plane that holds the
/// same value everywhere must give the same picture through the full kernel.
#[test]
fn uniform_inputs_match_planes_of_the_same_value() {
    let mut covered = 0;
    for entry in operations() {
        let field = |i: &Input| {
            ["gray", "color", "normal"]
                .into_iter()
                .find(|k| i.kind.split('|').any(|part| part == *k))
        };
        let blocked =
            |i: &Input| ["path", "layout", "region", "solid", "pile", "model"].contains(&i.kind);
        if !entry.inputs.iter().any(|i| field(i).is_some()) || entry.inputs.iter().any(blocked) {
            continue;
        }
        if ["layout", "region", "solid", "pile", "model"].contains(&entry.output.as_str()) {
            continue;
        }
        for value in ["0", "-0", ".37", "1", "-.6"] {
            // Adding would turn a negative zero positive.
            let plane = if value == "-0" { "u()*ug" } else { "z+ug" };
            let mut s = Session::default();
            s.apply(&format!(
                "z=u()*0; ug={value}; pg={plane}
                 uc=rgb({value},.2,.9); pc=rgb_channels(pg,z+.2,z+.9)
                 un=normal(ug,.1); pn=normal(pg,.1)
                 uniform={}; plane={}",
                call(entry, |i| field(i).map(|k| format!("u{}", &k[..1]))),
                call(entry, |i| field(i).map(|k| format!("p{}", &k[..1]))),
            ))
            .unwrap_or_else(|e| panic!("{}: {e}", entry.name));
            assert_eq!(
                bits(&mut s, "uniform"),
                bits(&mut s, "plane"),
                "{} at {value}",
                entry.name
            );
        }
        covered += 1;
    }
    assert!(covered > 60, "{covered}");
}

#[test]
fn values_outside_a_documented_range_are_refused() {
    let mut covered = 0;
    for entry in operations() {
        for target in entry.inputs.iter().filter(|i| i.range.is_some()) {
            let range = target.range.unwrap();
            let step = if target.kind == "integer" { 1. } else { 0.001 };
            let below = range
                .min()
                .map(|(x, inclusive)| if inclusive { x - step } else { x });
            let above = range
                .max()
                .map(|(x, inclusive)| if inclusive { x + step } else { x });
            for value in [below, above].into_iter().flatten() {
                let source = format!(
                    "result={}",
                    call(entry, |i| (i.name == target.name)
                        .then(|| value.to_string()))
                );
                assert!(
                    Session::default().apply(&source).is_err(),
                    "accepted {source}"
                );
                covered += 1;
            }
        }
    }
    assert!(covered > 90, "{covered}");
}

#[test]
fn worker_count_never_changes_a_result() {
    for entry in operations() {
        let render = |threads| {
            EngineConfig::new(threads).run(|| {
                let mut s = Session::default();
                s.apply(&entry.example).unwrap();
                let run = s.evaluate(&["result"], 61, 43).unwrap();
                format!(
                    "{:?}{:?}{:?}{:?}",
                    run.get("result"),
                    run.color("result"),
                    run.normal("result"),
                    run.region("result")
                )
            })
        };
        assert_eq!(render(1), render(4), "{}", entry.name);
    }
}
