use std::{hint::black_box, time::Instant};
use strata::{Error, Session};

const SOURCE: &str = "base=noise(47,8,5); detail=noise(11,32,20); gain=.3;
scaled=detail*gain; mixed=base+scaled; mask=clamp(mixed,0,1); rough=invert(base)";

fn main() -> Result<(), Error> {
    let mut s = Session::default();
    let mut times = [Vec::new(), Vec::new(), Vec::new()];
    println!("1024x640, 20 trials, single thread");
    for trial in 0..21 {
        s.apply(SOURCE)?;
        s.clear_cache();
        for (i, (label, hits, evaluated)) in [("cold", 0, 7), ("warm", 7, 0), ("gain", 3, 4)]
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
            if trial > 0 {
                times[i].push(elapsed);
            }
            if trial == 20 {
                let t = &mut times[i];
                t.sort_unstable();
                println!(
                    "{label}: median={:?} p95={:?} hits={hits} evaluated={evaluated}",
                    (t[9] + t[10]) / 2,
                    t[18]
                );
            }
        }
    }
    Ok(())
}
