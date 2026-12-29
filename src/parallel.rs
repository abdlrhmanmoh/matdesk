//! Scoped row workers. Results never depend on worker count or scheduling.
use crate::Error;
use std::{
    panic::resume_unwind,
    sync::{LazyLock, Mutex},
    thread,
};

static WORKERS: LazyLock<usize> =
    LazyLock::new(|| thread::available_parallelism().map_or(1, |n| n.get().min(8)));

/// Split whole rows among up to eight threads, at least `grain` elements each.
/// `run` receives the first row index and the rows to fill.
pub(crate) fn rows<T: Send>(
    out: &mut [T],
    row: usize,
    grain: usize,
    run: impl Fn(usize, &mut [T]) -> Result<(), Error> + Sync,
) -> Result<(), Error> {
    let workers = (*WORKERS).min(out.len() / grain);
    split(out, row, workers, run)
}

fn split<T: Send>(
    out: &mut [T],
    row: usize,
    workers: usize,
    run: impl Fn(usize, &mut [T]) -> Result<(), Error> + Sync,
) -> Result<(), Error> {
    if workers < 2 {
        return run(0, out);
    }
    // Smaller chunks than workers balance uneven rows such as a sphere's.
    let count = (out.len() / row).div_ceil(4 * workers);
    let queue = Mutex::new(out.chunks_mut(count * row).enumerate());
    let work = || {
        loop {
            let next = queue.lock().unwrap().next();
            let Some((i, chunk)) = next else {
                return Ok(());
            };
            run(i * count, chunk)?;
        }
    };
    thread::scope(|scope| {
        // The caller also drains the queue, so a refused thread only costs speed.
        let helpers: Vec<_> = (1..workers)
            .map_while(|_| thread::Builder::new().spawn_scoped(scope, work).ok())
            .collect();
        helpers.into_iter().fold(work(), |result, helper| {
            result.and(helper.join().unwrap_or_else(|panic| resume_unwind(panic)))
        })
    })
}

/// Evaluate an expensive per-pixel function. Cheap arithmetic is faster serially.
pub(crate) fn pixels<T: Copy + Default + Send>(
    len: usize,
    finite: impl Fn(&T) -> bool + Sync,
    at: impl Fn(usize) -> T + Sync,
) -> Result<Vec<T>, Error> {
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| Error::InvalidExtent)?;
    out.resize(len, T::default());
    rows(&mut out, 1, 8192, |first, chunk| {
        for (i, x) in chunk.iter_mut().enumerate() {
            *x = at(first + i);
            if !finite(x) {
                return Err(Error::NonFinite);
            }
        }
        Ok(())
    })?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_filled_once_for_any_worker_count() {
        for (width, height) in [(1, 1), (7, 3), (3, 101), (64, 33)] {
            for workers in [0, 1, 2, 5, 8, 40] {
                let mut out = vec![0; width * height];
                split(&mut out, width, workers, |first, chunk| {
                    assert_eq!(chunk.len() % width, 0);
                    for (i, x) in chunk.iter_mut().enumerate() {
                        *x += first * width + i + 1;
                    }
                    Ok(())
                })
                .unwrap();
                assert!(out.iter().enumerate().all(|(i, &x)| x == i + 1));
            }
        }
    }

    #[test]
    fn any_chunk_can_fail_the_run() {
        for bad in [0, 37, 99_999] {
            let at = |i| if i == bad { f32::NAN } else { 1. };
            assert_eq!(
                pixels(100_000, |x: &f32| x.is_finite(), at),
                Err(Error::NonFinite)
            );
        }
    }
}
