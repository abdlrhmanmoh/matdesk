//! What the server keeps between two calls: the last session with the results of its steps,
//! and an export that nobody waited for. Neither is a state of its own. Every call reads its
//! files again, and a result counts only for a step whose content and inputs are the same.
use super::{CHECK_SIZE, MATERIALS, PARTS};
use crate::Result;
use matdesk::Session;
use std::{
    cell::{Cell, RefCell},
    fs,
    io::Write as _,
    ops::{Deref, DerefMut},
    sync::mpsc,
    time::{Duration, Instant},
};

/// Bytes of results that stay in memory.
pub(super) const ROOM: usize = 512 << 20;
/// Time between two signs of life of a long call.
const SIGN: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct Kept {
    session: RefCell<Option<Session>>,
    affordable: Cell<u32>,
    /// What an export of this call says.
    pub exported: RefCell<Option<String>>,
    /// Exports whose answers nobody took, and whether this call's answer names them.
    missed: RefCell<String>,
    reminded: Cell<bool>,
}

/// The session for one call. It goes back when the call ends, also with an error, but not
/// after a panic.
pub(super) struct Held<'a> {
    kept: &'a Kept,
    session: Option<Session>,
}
impl Deref for Held<'_> {
    type Target = Session;
    fn deref(&self) -> &Session {
        self.session.as_ref().expect("held until dropped")
    }
}
impl DerefMut for Held<'_> {
    fn deref_mut(&mut self) -> &mut Session {
        self.session.as_mut().expect("held until dropped")
    }
}
impl Drop for Held<'_> {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            *self.kept.session.borrow_mut() = self.session.take();
        }
    }
}

impl Kept {
    /// Say what was finished after the client stopped waiting.
    pub fn remind(&self, answer: &mut String) {
        let missed = self.missed.borrow();
        if !missed.is_empty() {
            *answer += "\nFinished after you stopped waiting for it:\n";
            *answer += &missed;
            self.reminded.set(true);
        }
    }
    /// The answer of a call went out, or the client had given up on it.
    pub fn settle(&self, sent: bool) {
        let exported = self.exported.take();
        let reminded = self.reminded.take();
        if !sent {
            *self.missed.borrow_mut() += &exported.unwrap_or_default();
        } else if reminded {
            self.missed.take();
        }
    }

    /// To load a graph into.
    pub fn session(&self) -> Held<'_> {
        let mut session = self.session.take().unwrap_or_default();
        session.set_cache_budget(ROOM);
        // The last call may have looked at another set of maps.
        session.use_set(0);
        Held {
            kept: self,
            session: Some(session),
        }
    }

    /// The largest square render that stays well inside the minute that clients wait for an
    /// answer, judged by how long the steps of the small check took when they were made.
    /// Nearly the same is the same as last time, so that its results still fit.
    pub fn affordable(&self, session: &Session) -> u32 {
        const PATIENCE: f64 = 24.;
        let check = session.cost(CHECK_SIZE, CHECK_SIZE).as_secs_f64();
        let scale = (PATIENCE / check.max(1e-3)).sqrt();
        let now = (f64::from(CHECK_SIZE) * scale).min(8192.) as u32;
        let last = self.affordable.get();
        if (now * 2 / 3..=now + now / 10).contains(&last) {
            return last;
        }
        self.affordable.set(now);
        now
    }
}

/// Runs `work` and tells the client every few seconds that it goes on, if it asked for
/// that with a token. Many clients then wait longer.
pub(super) fn with_signs<T>(token: Option<&super::Value>, work: impl FnOnce() -> T) -> T {
    let Some(token) = token else {
        return work();
    };
    let sign = |seconds: u64| {
        super::object([
            ("jsonrpc", "2.0".into()),
            ("method", "notifications/progress".into()),
            (
                "params",
                super::object([
                    ("progressToken", token.clone()),
                    ("progress", super::number(seconds)),
                    ("message", format!("rendering, {seconds} s").into()),
                ]),
            ),
        ])
        .to_string()
    };
    let (done, wait) = mpsc::channel::<()>();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let started = Instant::now();
            while wait.recv_timeout(SIGN) == Err(mpsc::RecvTimeoutError::Timeout) {
                let mut out = std::io::stdout().lock();
                let line = sign(started.elapsed().as_secs());
                // The answer meets the same end if the client is gone.
                let _ = writeln!(out, "{line}").and_then(|()| out.flush());
            }
        });
        let result = work();
        drop(done);
        result
    })
}

/// Load a ready material that is not in the folder, with the others it is built from.
pub(super) fn show_ready(
    session: &mut Session,
    name: &str,
    set: &[(String, String)],
) -> Result<()> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let count = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("matdesk-{}-{count}", std::process::id()));
    fs::create_dir(&dir)?;
    let loaded = (|| -> Result<()> {
        for (name, source) in MATERIALS {
            fs::write(dir.join(format!("{name}.matdesk")), source)?;
        }
        for (name, bytes) in PARTS {
            let file = dir.join(name);
            fs::create_dir_all(file.parent().unwrap_or(&dir))?;
            fs::write(file, bytes)?;
        }
        session.load_within(&dir, format!("{name}.matdesk"), None, set)?;
        Ok(())
    })();
    // Only the copies made above.
    for (name, _) in MATERIALS {
        let _ = fs::remove_file(dir.join(format!("{name}.matdesk")));
    }
    for (name, _) in PARTS {
        let _ = fs::remove_file(dir.join(name));
        if let Some((folder, _)) = name.split_once('/') {
            let _ = fs::remove_dir(dir.join(folder));
        }
    }
    let _ = fs::remove_dir(&dir);
    loaded
}
