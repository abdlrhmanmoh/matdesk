//! Scoped row workers. Results never depend on worker count or scheduling.
use crate::Error;
use std::{
    cell::Cell,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{LazyLock, Mutex},
    thread,
};

/// Default upper bound on worker threads, including the calling thread.
pub const DEFAULT_MAX_THREADS: usize = 8;

static DEFAULT_WORKERS: LazyLock<usize> = LazyLock::new(|| {
    thread::available_parallelism().map_or(1, |n| n.get().min(DEFAULT_MAX_THREADS))
});

thread_local! {
    static WORKER_LIMIT: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Settings for pure CPU kernels. The default uses available parallelism, capped
/// at eight threads; results never depend on the worker count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineConfig {
    /// Upper bound on worker threads, including the calling thread; zero behaves
    /// like one.
    pub threads: usize,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            threads: *DEFAULT_WORKERS,
        }
    }
}

impl EngineConfig {
    pub const fn new(threads: usize) -> Self {
        Self { threads }
    }
    /// What applies on this thread now.
    pub fn current() -> Self {
        Self::new(workers())
    }
    /// Run `f` on this thread with these worker settings; kernels spawned from it
    /// inherit the same limit. Nested calls restore the previous setting.
    /// The setting is thread-local and applies to work started inside `f`.
    pub fn run<R>(self, f: impl FnOnce() -> R) -> R {
        struct Restore(Option<usize>);
        impl Drop for Restore {
            fn drop(&mut self) {
                WORKER_LIMIT.with(|limit| limit.set(self.0));
            }
        }
        let previous = WORKER_LIMIT.with(|limit| limit.replace(Some(self.threads.max(1))));
        let _restore = Restore(previous);
        f()
    }
}

fn configured_workers() -> Option<usize> {
    WORKER_LIMIT.with(Cell::get)
}

fn worker_limit() -> usize {
    configured_workers().unwrap_or(*DEFAULT_WORKERS).max(1)
}

/// The configured worker limit, including the calling thread.
pub(crate) fn workers() -> usize {
    worker_limit()
}

/// Split whole rows among at most the configured worker limit, at least `grain`
/// elements each. `run` receives the first row index and the rows to fill.
pub(crate) fn rows<T: Send>(
    out: &mut [T],
    row: usize,
    grain: usize,
    run: impl Fn(usize, &mut [T]) -> Result<(), Error> + Sync,
) -> Result<(), Error> {
    let workers = worker_limit().min(out.len() / grain);
    split(out, row, workers, run)
}

fn guarded<T>(run: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    catch_unwind(AssertUnwindSafe(run)).unwrap_or(Err(Error::WorkerPanic))
}

fn split<T: Send>(
    out: &mut [T],
    row: usize,
    workers: usize,
    run: impl Fn(usize, &mut [T]) -> Result<(), Error> + Sync,
) -> Result<(), Error> {
    if workers < 2 {
        return guarded(|| run(0, out));
    }
    // Smaller chunks than workers balance uneven rows such as a sphere's.
    let count = (out.len() / row).div_ceil(4 * workers);
    let queue = Mutex::new(out.chunks_mut(count * row).enumerate());
    let work = || {
        loop {
            let next = queue.lock().unwrap_or_else(|e| e.into_inner()).next();
            let Some((i, chunk)) = next else {
                return Ok(());
            };
            run(i * count, chunk)?;
        }
    };
    team(workers, work)
}

/// Run `work` on this thread and on `workers - 1` others.
fn team(workers: usize, work: impl Fn() -> Result<(), Error> + Sync) -> Result<(), Error> {
    let work = || guarded(&work);
    if workers < 2 {
        return work();
    }
    let inherited = configured_workers();
    thread::scope(|scope| {
        // The caller also drains the queue, so a refused thread only costs speed.
        let helpers: Vec<_> = (1..workers)
            .map_while(|_| {
                thread::Builder::new()
                    .spawn_scoped(scope, || {
                        if let Some(limit) = inherited {
                            WORKER_LIMIT.with(|cell| cell.set(Some(limit)));
                        }
                        work()
                    })
                    .ok()
            })
            .collect();
        let mut result = work();
        for helper in helpers {
            let joined = helper.join().unwrap_or(Err(Error::WorkerPanic));
            if result.is_ok() {
                result = joined;
            }
        }
        result
    })
}

/// Whether the processor has the instructions that the wide copies of kernels use. With
/// `MATDESK_PLAIN` in the environment they stay unused, to check that nothing changes.
#[cfg(target_arch = "x86_64")]
pub(crate) fn wide() -> bool {
    static PLAIN: LazyLock<bool> = LazyLock::new(|| std::env::var_os("MATDESK_PLAIN").is_some());
    !*PLAIN && std::arch::is_x86_feature_detected!("avx2")
}

/// Zeros straight from the system: the workers that fill them also touch them first.
pub(crate) fn zeros<T: Copy + Default>(len: usize) -> Result<Vec<T>, Error> {
    // `vec!` would end the program where this is refused.
    Vec::<T>::new()
        .try_reserve_exact(len)
        .map_err(|_| Error::InvalidExtent)?;
    Ok(vec![T::default(); len])
}

/// Hand out `items` one by one. Each worker has a memory of its own, which `finish` gets
/// back when nothing failed.
pub(crate) fn each<T: Send, M>(
    items: impl Iterator<Item = T> + Send,
    workers: usize,
    memory: impl Fn() -> M + Sync,
    run: impl Fn(&mut M, T) -> Result<(), Error> + Sync,
    finish: impl Fn(M) + Sync,
) -> Result<(), Error> {
    let queue = Mutex::new(items);
    team(workers, || {
        let mut memory = memory();
        loop {
            let next = queue.lock().unwrap_or_else(|e| e.into_inner()).next();
            let Some(item) = next else {
                finish(memory);
                return Ok(());
            };
            run(&mut memory, item)?;
        }
    })
}

/// Fill a map of `width` texels per row, some rows at a time. `run` gets the first row
/// and a memory for what rows share, which may only save work.
pub(crate) fn bands<S>(
    [width, height]: [u32; 2],
    memory: impl Fn() -> S + Sync,
    run: impl Fn(&mut S, usize, &mut [f32]) + Sync,
) -> Result<Vec<f32>, Error> {
    let width = width as usize;
    let len = width
        .checked_mul(height as usize)
        .filter(|len| *len > 0)
        .ok_or(Error::InvalidExtent)?;
    let mut out = zeros(len)?;
    rows(&mut out, width, 8192, |first, band| {
        run(&mut memory(), first, band);
        if band.iter().all(|x| x.is_finite()) {
            Ok(())
        } else {
            Err(Error::NonFinite)
        }
    })?;
    Ok(out)
}

/// Evaluate an expensive per-pixel function. Cheap arithmetic is faster serially.
pub(crate) fn pixels<T: Copy + Default + Send>(
    len: usize,
    finite: impl Fn(&T) -> bool + Sync,
    at: impl Fn(usize) -> T + Sync,
) -> Result<Vec<T>, Error> {
    pixels_with(len, finite, || (), |(), i| at(i))
}

/// Like `pixels`, with a memory that each run of neighbors starts afresh. It may only
/// save work: no value may depend on it.
pub(crate) fn pixels_with<T: Copy + Default + Send, S>(
    len: usize,
    finite: impl Fn(&T) -> bool + Sync,
    memory: impl Fn() -> S + Sync,
    at: impl Fn(&mut S, usize) -> T + Sync,
) -> Result<Vec<T>, Error> {
    let mut out = zeros(len)?;
    rows(&mut out, 1, 8192, |first, chunk| {
        let mut memory = memory();
        for (i, x) in chunk.iter_mut().enumerate() {
            *x = at(&mut memory, first + i);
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

    #[test]
    fn worker_panics_become_errors() {
        for workers in [1, 2, 8] {
            EngineConfig::new(workers).run(|| {
                for bad in [0, 37, 99_999] {
                    let at = |i| {
                        if i == bad {
                            panic!("injected kernel panic");
                        }
                        1.
                    };
                    assert_eq!(
                        pixels(100_000, |x: &f32| x.is_finite(), at),
                        Err(Error::WorkerPanic)
                    );
                }
            });
        }
    }

    #[test]
    fn nested_engine_config_restores_outer_limit() {
        assert_eq!(configured_workers(), None);
        EngineConfig::new(3).run(|| {
            assert_eq!(configured_workers(), Some(3));
            EngineConfig::new(0).run(|| assert_eq!(configured_workers(), Some(1)));
            assert_eq!(configured_workers(), Some(3));
            EngineConfig::new(5).run(|| assert_eq!(configured_workers(), Some(5)));
            assert_eq!(configured_workers(), Some(3));
        });
        assert_eq!(configured_workers(), None);
    }

    #[test]
    fn configured_worker_counts_do_not_change_results() {
        let expected: Vec<_> = (0..10_000).collect();
        for threads in [1, 2, 4, 16] {
            let mut out = vec![0u32; 10_000];
            EngineConfig::new(threads)
                .run(|| {
                    rows(&mut out, 1, 100, |first, chunk| {
                        for (i, x) in chunk.iter_mut().enumerate() {
                            *x = first as u32 + i as u32;
                        }
                        Ok(())
                    })
                })
                .unwrap();
            assert_eq!(out, expected);
        }
    }
}
