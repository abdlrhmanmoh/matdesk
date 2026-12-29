use matdesk::inspect::{MAPS, Material, View};
use matdesk::{Error, Session};
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

const SOURCE: &str = "base=noise(47,8,5); detail=noise(11,32,20); gain=.3;
scaled=detail*gain; mixed=base+scaled; mask=clamp(mixed,0,1); rough=invert(base)";

fn main() -> Result<(), Error> {
    let mut s = Session::default();
    let mut times = [Vec::new(), Vec::new(), Vec::new()];
    println!("1024x640, 20 trials");
    for trial in 0..21 {
        s.apply(SOURCE)?;
        s.clear_cache();
        for (i, (label, hits, evaluated)) in [("cold", 0, 7), ("warm", 7, 0), ("gain edit", 3, 4)]
            .into_iter()
            .enumerate()
        {
            let start = Instant::now();
            if i == 2 {
                s.apply("gain=.6")?;
            }
            let run = s.evaluate(&["mask", "rough"], 1024, 640)?;
            black_box(run.get("mask").unwrap().pixels());
            let elapsed = start.elapsed();
            assert_eq!((run.hits(), run.evaluated_count()), (hits, evaluated));
            record(&mut times[i], trial, elapsed, label, &s);
            if trial == 20 {
                println!("  hits={hits} evaluated={evaluated}");
            }
        }
    }
    edit_bench()?;
    material_bench()
}

fn edit_bench() -> Result<(), Error> {
    let mut source = String::from("n0=noise(1,4); gain=.5;");
    for i in 1..50 {
        source += &format!("n{i}=clamp(n{}*.5+gain,0,1);", i - 1);
    }
    let mut s = Session::default();
    s.apply(&source)?;
    let mut times = Vec::new();
    println!("50 chained bindings, about 250 nodes: parse and commit only");
    for trial in 0..=20 {
        let patch = format!("n49=clamp(n0,0,.{})", trial + 1);
        let start = Instant::now();
        s.apply(&patch)?;
        record(&mut times, trial, start.elapsed(), "leaf edit", &s);
    }
    Ok(())
}

const MATERIAL: &str = "guide=noise(11,32,20); wide=blur(guide,.25);
stone=cells(47,9,6,.76); mask=histogram_scan(stone,.06,.02);
shoulder=bevel(mask,.025); height=slope_blur(shoulder,guide,.012,6,mode=min);
normal=normal(height,.022); ao=ao(height,.029); wear=curvature(height,.000035);
base_color=gradient_map(wear,rgb(.065,.063,.061),rgb(.42,.37,.31));
roughness=.82; metallic=0";

fn material_bench() -> Result<(), Error> {
    let mut s = Session::default();
    s.apply(MATERIAL)?;
    let mut samples = [const { Vec::new() }; 7];
    println!("320x200, 20 trials, staged evaluation with cached inputs");
    for trial in 0..=20 {
        s.clear_cache();
        s.evaluate(&["guide"], 320, 200)?;
        let mut stage = |i: usize, label: &str, targets: &[&str]| -> Result<(), Error> {
            let start = Instant::now();
            let run = s.evaluate(targets, 320, 200)?;
            let elapsed = start.elapsed();
            assert_eq!(run.evaluated_count(), targets.len(), "{label}");
            record(&mut samples[i], trial, elapsed, label, &s);
            Ok(())
        };
        stage(0, "blur sigma=.25", &["wide"])?;
        stage(1, "cells", &["stone"])?;
        stage(2, "mask", &["mask"])?;
        stage(3, "bevel", &["shoulder"])?;
        stage(4, "slope", &["height"])?;
        stage(5, "relief", &["normal", "ao", "wear"])?;
        let run = s.evaluate(&MAPS, 320, 200)?;
        let material = Material::new(&run)?;
        let view = View::Cube;
        let start = Instant::now();
        let rgb = material.render(view, 192, view.camera())?;
        let elapsed = start.elapsed();
        assert_eq!(black_box(rgb).len(), 192 * 192 * 3);
        record(&mut samples[6], trial, elapsed, "inspection cube 192", &s);
    }
    Ok(())
}

fn record(t: &mut Vec<Duration>, trial: usize, elapsed: Duration, label: &str, s: &Session) {
    if trial > 0 {
        t.push(elapsed);
    }
    if trial == 20 {
        t.sort_unstable();
        println!(
            "{label}: median={:?} p95={:?} cache_bytes={}",
            (t[9] + t[10]) / 2,
            t[18],
            s.cache_bytes()
        );
    }
}
