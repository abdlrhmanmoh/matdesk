//! The seam check: what it finds, whom it blames and what it leaves alone.
use matdesk::{
    Session, Warning,
    discovery::{Entry, Origin, nodes},
};

const SOURCES: &str = "n=fractal(3,6)
id=voronoi(5,8,output=shade)
";

fn check(line: &str) -> Vec<Warning> {
    let mut session = Session::default();
    session.apply(&format!("{SOURCES}z={line}")).unwrap();
    session.seams(&["z"])
}

#[test]
fn cuts_are_found_on_the_right_sides_and_blamed_on_the_step() {
    for (line, call, sides) in [
        ("rotate(n,30)", "rotate", "The edges of z"),
        ("scale(n,.7,1)", "scale", "The left and right edges"),
        ("skew(n,.5)", "skew", "The top and bottom edges"),
        ("crop(n,.2,.2,.5,1)", "crop", "The left and right edges"),
        ("polar(n)", "polar", "The edges of z"),
        ("rotate(id,45,resample=nearest)", "rotate", "The edges of z"),
        (
            "transform2d(n,.1,0,0,1,.8)",
            "transform2d",
            "The top and bottom",
        ),
        // The cut moves inwards, turns into relief or softens, but stays.
        (
            "rotate(n,30) | warp(n-.5,n-.5,.1)",
            "rotate",
            "The edges of z",
        ),
        ("translate(rotate(n,30),.3,.3)", "rotate", "The edges of z"),
        ("normal(rotate(n,30),.05)", "rotate", "The edges of z"),
        ("blur(rotate(n,30),.01)", "rotate", "The edges of z"),
        // Ramps that do not come round.
        ("smoothstep(u()*3,.5,2)", "smoothstep", "The left and right"),
        ("sample(n,u()+v()*.5,v())", "sample", "The top and bottom"),
        (
            "random(floor(u()*6.5),floor(v()*5),3)",
            "random",
            "The left and right",
        ),
        (
            "pixel_processor(0,7,v,2.5,wave,1)",
            "pixel_processor",
            "The top and bottom",
        ),
    ] {
        let found = check(line);
        let [warning] = found.as_slice() else {
            panic!("{line}: {found:?}");
        };
        assert_eq!(warning.call.as_deref(), Some(call), "{line}");
        assert_eq!((warning.kind, warning.line), ("seam", Some(3)), "{line}");
        assert!(
            warning.message.contains(sides),
            "{line}: {}",
            warning.message
        );
    }
}

#[test]
fn whole_repeats_and_real_edges_are_left_alone() {
    for line in [
        "rotate(n,90)",
        "scale(n,.5,-.25)",
        "skew(n,-2)",
        "tile(n,3,2,.3,.1)",
        "mirror(symmetry(n,3,2))",
        "transform2d(n,0,0,45,.70710678,.70710678)",
        "translate(n,.123,.4)",
        "sample(n,u()+v()*2,v()*3+n)",
        // Cells that end at the border, also where noise moves their edges.
        "random(floor(u()*6),floor(v()*5),3)",
        "fract(u()*7)*fract(v()*3)",
        "u()*4-floor(u()*4)",
        "random(modulo(floor(u()*5+(n-.5)*.2),5),floor(v()*2),1)",
        // Folds, and pictures that end before the border.
        "abs(u()-.5)*2",
        "normal(abs(v()-.5)*2,.1)",
        "u()*(1-u())*v()*(1-v())*16",
        "rotate(1-smoothstep(circle(.5,.5,.2),0,.05),33)",
        // A stamp is a finite picture.
        "splatter(scatter_layout(3,30,.1,.3,360),0,rotate(n,20))",
        "region_map(flood_fill(n),rotate(n,20))",
        // A ramp on its own is a coordinate, not a picture.
        "u()",
        "v()*3-1",
        // Nothing sharp is left.
        "blur(rotate(n,30),.1)",
    ] {
        assert_eq!(check(line), [], "{line}");
    }
}

#[test]
fn one_step_gives_one_warning_for_all_maps() {
    let mut session = Session::default();
    session
        .replace_inline(
            "graph Cut(turn: number = 30)
local Turned(a:gray, by=1)
out b = rotate(a,$by)
end
grain = @Turned(a=fractal(3,6),by=$turn)
out height = grain*.5
out normal = normal(height,.05)
out ao = 1
out base_color = blend(rgb(1,0,0),rgb(0,0,1),grain)
out roughness = u()
out metallic = 0
",
            &[],
        )
        .unwrap();
    let warnings = session.steps(48, 48).unwrap().warnings;
    let seams: Vec<_> = warnings.iter().filter(|w| w.kind == "seam").collect();
    // A map that is a plain ramp shows its jump.
    let [ramp, cut] = seams.as_slice() else {
        panic!("{seams:?}");
    };
    let (ramp, cut) = if ramp.node == "roughness" {
        (ramp, cut)
    } else {
        (cut, ramp)
    };
    assert!(ramp.message.contains("left and right edges of roughness"));
    assert_eq!((cut.node.as_str(), cut.line), ("grain.b", Some(5)));
    for part in ["base_color, normal, height", "inside Turned, at rotate"] {
        assert!(cut.message.contains(part), "{}", cut.message);
    }
    let turned = [("turn".to_string(), "90".to_string())];
    let text = "graph Cut(turn: number = 30)\nout a = rotate(fractal(3,6),$turn)";
    session.replace_inline(text, &turned).unwrap();
    assert_eq!(session.seams(&["a"]), []);
}

/// Calls of a ready graph with its defaults, then with each number at both ends.
fn calls(entry: &Entry) -> Vec<String> {
    let fields = entry.inputs.iter().filter(|i| i.default.is_none());
    let fields: Vec<_> = fields
        .map(|i| match (i.kind, i.name) {
            ("gray", "id") => "id=b.id".to_string(),
            ("gray", "px") => "px=b.px".to_string(),
            ("gray", "py") => "py=b.py".to_string(),
            ("gray", "edge") => "edge=b.edge".to_string(),
            ("gray", name) => format!("{name}=n"),
            ("path", name) => format!("{name}=path(0,1,0,.5,.3,.3,.7,.7,1,.5)"),
            ("model", name) => format!("{name}=model(block)"),
            (_, name) => format!("{name}=rgb(.6,.3,.1)"),
        })
        .collect();
    let mut sets = vec![String::new()];
    for input in entry.inputs.iter().filter(|i| i.default.is_some()) {
        let ends = input.range.map(|r| [r.min(), r.max()]);
        for (end, _) in ends.into_iter().flatten().flatten() {
            // Large counts take long and show nothing more.
            let low = input.range.and_then(|r| r.min()).map_or(0., |(low, _)| low);
            sets.push(format!("{}={}", input.name, end.min(low.max(40.))));
        }
    }
    let call = |set: &String| {
        let all: Vec<_> = fields
            .iter()
            .chain((!set.is_empty()).then_some(set))
            .cloned()
            .collect();
        format!("@{}({})", entry.name, all.join(","))
    };
    sets.iter().map(call).collect()
}

/// Every output of one call that does not repeat.
fn broken(entry: &Entry, call: &str) -> Vec<String> {
    let mut session = Session::default();
    let text = format!("{SOURCES}b=@Tiles(columns=3,rows=3)\nz={call}");
    session
        .apply(&text)
        .unwrap_or_else(|e| panic!("{call}: {e}"));
    let port = |output: &str| match output.split_once(':') {
        Some((port, _)) => format!("z.{port}"),
        None => "z".into(),
    };
    let outputs: Vec<_> = entry.output.split(", ").map(port).collect();
    let names: Vec<_> = outputs.iter().map(String::as_str).collect();
    let warnings = session.seams(&names);
    warnings.iter().map(|w| format!("{call}: {w}")).collect()
}

#[test]
fn ready_graphs_repeat_with_every_setting() {
    let work: Vec<_> = nodes("")
        .filter(|e| e.origin == Origin::Graph)
        // One picture, not a tile.
        .filter(|e| e.category != "generator/sprite")
        .flat_map(|e| calls(e).into_iter().map(move |call| (e, call)))
        .collect();
    assert!(work.len() > 200);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let check = || {
        let mut found = Vec::new();
        while let Some((entry, call)) =
            work.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
        {
            found.extend(broken(entry, call));
        }
        found
    };
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let failures: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(check)).collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap())
            .collect()
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
