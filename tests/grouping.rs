//! `evaluate` works off one step at a time and `evaluate_outputs` groups them.
use matdesk::{EngineConfig, Run, Session};

fn bits(run: &Run, name: &str) -> Vec<u32> {
    match (run.get(name), run.color(name).or(run.normal(name))) {
        (Some(gray), _) => gray.pixels().iter().map(|x| x.to_bits()).collect(),
        (_, Some(color)) => {
            let pixels = color.pixels();
            pixels.iter().flat_map(|c| c.map(f32::to_bits)).collect()
        }
        _ => panic!("no picture {name}"),
    }
}
fn warnings(run: &Run) -> Vec<String> {
    run.warnings().iter().map(ToString::to_string).collect()
}

#[test]
fn grouped_steps_give_the_bits_of_single_ones() {
    for file in [
        "agent/broken_tiles",
        "broken_plaster",
        "weathered_steel",
        "cable_sweater",
        "brick_wall/compact",
        "marble/slab",
        "oak/planks",
    ] {
        let mut s = Session::default();
        s.set_cache_budget(0);
        s.load(format!("examples/{file}.matdesk")).unwrap();
        let maps = s.maps();
        let (w, h) = (320, 224);
        let run = s.evaluate(&maps, w, h).unwrap();
        let single: Vec<_> = maps.iter().map(|m| bits(&run, m)).collect();
        let warned = warnings(&run);
        for workers in [1, 3] {
            let run = EngineConfig::new(workers)
                .run(|| s.evaluate_outputs(&maps, w, h))
                .unwrap();
            for (map, single) in maps.iter().zip(&single) {
                assert!(bits(&run, map) == *single, "{file}: {map}");
            }
            assert_eq!(warnings(&run), warned, "{file}");
        }
    }
}

#[test]
fn other_names_for_repeated_steps_change_nothing() {
    let mut s = Session::default();
    s.set_cache_budget(0);
    s.apply("a=fractal(7,4); b=fractal(7,4); c=a; d=b; out=a*.4+b*.3+c*.2+d*.1")
        .unwrap();
    let single = bits(&s.evaluate(&["out"], 320, 224).unwrap(), "out");
    for workers in [1, 3] {
        let run = EngineConfig::new(workers).run(|| s.evaluate_outputs(&["out"], 320, 224));
        assert!(bits(&run.unwrap(), "out") == single);
    }
}

#[test]
fn a_failure_in_a_group_names_its_step() {
    let mut s = Session::default();
    s.apply(
        "g=gradient(); a=g*1e30; b=a*1e30; c=b+1; d=c*0
         ok=a*.5",
    )
    .unwrap();
    let single = s.evaluate(&["ok", "d"], 256, 256).err().unwrap();
    let group = s.evaluate_outputs(&["ok", "d"], 256, 256).err().unwrap();
    assert_eq!(group.to_string(), single.to_string());
    assert!(single.to_string().contains('b'), "{single}");
}
