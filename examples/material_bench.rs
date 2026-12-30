//! One material/domain/worker configuration. See scripts/benchmark.py for the matrix.
use matdesk::{EngineConfig, Run, Session, inspect::MAPS};
use std::{env, error::Error, hint::black_box, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Case<'a> {
    path: &'a str,
    width: u32,
    height: u32,
    edit: Vec<(String, String)>,
}

// Compare the actual floating-point fields outside the timed trials. No PNG
// quantization: an unchanged output should be bit-for-bit identical.
fn snapshot(run: &Run<'_>) -> Vec<Vec<u32>> {
    MAPS.iter()
        .map(|name| {
            if let Some(f) = run.get(name) {
                f.pixels().iter().map(|v| v.to_bits()).collect()
            } else {
                let f = run.color(name).or_else(|| run.normal(name)).unwrap();
                f.pixels()
                    .iter()
                    .flat_map(|v| v.map(f32::to_bits))
                    .collect()
            }
        })
        .collect()
}

impl Case<'_> {
    fn trial(&self, trial: usize, workers: usize, verify: bool) -> Result<()> {
        // Start with a new session every time. Never let previous edits warm a trial.
        let mut session = Session::default();
        let start = Instant::now();
        session.load(self.path)?;
        let elapsed = start.elapsed().as_nanos();
        println!("{workers},{trial},load,{elapsed},0,0,0");
        let mut baseline = None;
        for phase in ["cold", "warm", "edit"] {
            if phase == "edit" && self.edit.is_empty() {
                break;
            }
            let start = Instant::now();
            if phase == "edit" {
                session.load_with_parameters(self.path, &self.edit)?;
            }
            let run = session.evaluate_outputs(&MAPS, self.width, self.height)?;
            black_box(&run);
            let elapsed = start.elapsed().as_nanos();
            let hits = run.hits();
            let evaluated = run.evaluated_count();
            if verify {
                if phase == "cold" {
                    baseline = Some(snapshot(&run));
                } else {
                    let pixels = snapshot(&run);
                    let changed: Vec<_> = MAPS
                        .iter()
                        .zip(baseline.as_ref().unwrap().iter().zip(&pixels))
                        .filter_map(|(name, (old, new))| (old != new).then_some(*name))
                        .collect();
                    if phase == "warm" {
                        assert!(changed.is_empty(), "warm pixels changed: {changed:?}");
                    } else {
                        eprintln!("{}: {}", self.edit[0].0, changed.join("+"));
                    }
                }
            }
            println!(
                "{workers},{trial},{phase},{elapsed},{hits},{evaluated},{}",
                session.cache_bytes()
            );
        }
        Ok(())
    }
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [path, w, h, workers, trials, edit] = args.as_slice() else {
        return Err("expected FILE WIDTH HEIGHT THREADS|default TRIALS NAME=VALUE|-".into());
    };
    let config = if workers == "default" {
        EngineConfig::default()
    } else {
        EngineConfig::new(workers.parse()?)
    };
    let trials: usize = trials.parse()?;
    let case = Case {
        path,
        width: w.parse()?,
        height: h.parse()?,
        edit: if edit == "-" {
            vec![]
        } else {
            let (k, v) = edit.split_once('=').ok_or("expected NAME=VALUE")?;
            vec![(k.into(), v.into())]
        },
    };
    if !(1..=256).contains(&config.threads) {
        return Err("expected 1..256 workers".into());
    }
    config.run(|| {
        for trial in 0..=trials {
            // Zero trials requests a separate correctness pass, so snapshot
            // allocations cannot inflate the timed process's RSS.
            case.trial(trial, config.threads, trials == 0)?;
        }
        Ok(())
    })
}
