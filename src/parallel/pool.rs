//! Threads that wait for work instead of being made for every kernel. Making eight takes
//! as long as a small kernel, and a render has hundreds of kernels.
use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
};

/// Work that lives on the stack of a caller, who waits in `share` until nobody runs it.
struct Task {
    work: *const (dyn Fn() + Sync),
    running: Mutex<usize>,
    idle: Condvar,
}
// SAFETY: `work` may be called from any thread and lives as long as `share` says.
unsafe impl Send for Task {}
unsafe impl Sync for Task {}

#[derive(Default)]
struct Pool {
    /// One entry for every helper that a task still hopes for.
    open: VecDeque<Arc<Task>>,
    threads: usize,
}
static POOL: Mutex<Pool> = Mutex::new(Pool {
    open: VecDeque::new(),
    threads: 0,
});
static MORE: Condvar = Condvar::new();

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Run `work` here and on up to `helpers` other threads at once. Helpers that are still busy
/// elsewhere when it is done here never start, so `work` must not count on them; this also
/// lets work share out work of its own. `work` must not panic.
pub(super) fn share(helpers: usize, work: &(dyn Fn() + Sync)) {
    let work: *const (dyn Fn() + Sync + '_) = work;
    // SAFETY: only the lifetime changes. The end of this function waits for every call.
    let work = unsafe {
        std::mem::transmute::<*const (dyn Fn() + Sync + '_), *const (dyn Fn() + Sync + 'static)>(
            work,
        )
    };
    let task = Arc::new(Task {
        work,
        running: Mutex::new(0),
        idle: Condvar::new(),
    });
    /// Waits also when `work` panics here after all.
    struct End<'a>(&'a Arc<Task>);
    impl Drop for End<'_> {
        fn drop(&mut self) {
            lock(&POOL).open.retain(|t| !Arc::ptr_eq(t, self.0));
            let mut running = lock(&self.0.running);
            while *running > 0 {
                let woken = self.0.idle.wait(running);
                running = woken.unwrap_or_else(PoisonError::into_inner);
            }
        }
    }
    let _end = End(&task);
    {
        let mut pool = lock(&POOL);
        while pool.threads < helpers {
            // A refused thread only costs speed.
            if thread::Builder::new().spawn(help).is_err() {
                break;
            }
            pool.threads += 1;
        }
        let some = helpers.min(pool.threads);
        pool.open.extend((0..some).map(|_| Arc::clone(&task)));
    }
    for _ in 0..helpers {
        MORE.notify_one();
    }
    // SAFETY: it is still borrowed here.
    unsafe { (*work)() };
}

fn help() {
    let mut pool = lock(&POOL);
    loop {
        let Some(task) = pool.open.pop_front() else {
            pool = MORE.wait(pool).unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        // Counted while the pool is locked: `End` either finds the entry or the count.
        *lock(&task.running) += 1;
        drop(pool);
        struct Done(Arc<Task>);
        impl Drop for Done {
            fn drop(&mut self) {
                *lock(&self.0.running) -= 1;
                self.0.idle.notify_all();
            }
        }
        let done = Done(task);
        // SAFETY: the count keeps the caller waiting until `done` goes.
        unsafe { (*done.0.work)() };
        drop(done);
        pool = lock(&POOL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    #[test]
    fn work_in_work_and_many_callers_finish_every_piece() {
        let sum = AtomicUsize::new(0);
        thread::scope(|scope| {
            for _ in 0..6 {
                scope.spawn(|| {
                    for _ in 0..50 {
                        let outer = AtomicUsize::new(0);
                        share(5, &|| {
                            while outer.fetch_add(1, Relaxed) < 8 {
                                let inner = AtomicUsize::new(0);
                                share(3, &|| {
                                    while inner.fetch_add(1, Relaxed) < 10 {
                                        sum.fetch_add(1, Relaxed);
                                    }
                                });
                            }
                        });
                    }
                });
            }
        });
        assert_eq!(sum.into_inner(), 6 * 50 * 8 * 10);
    }
}
