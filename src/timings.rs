//! Where the time of a render goes, for `--timings`.
use crate::{Node, graph::Stage};
use std::{cell::RefCell, fmt::Write, time::Duration};

/// One step that was computed. Steps that shared a pass over the tile share its time evenly.
#[derive(Debug, Clone, PartialEq)]
pub struct Timing {
    /// Name in the document, with what it calls after `#`.
    pub step: String,
    /// The shared graph whose text holds the step, unless the document does.
    pub graph: Option<String>,
    /// Line of that text.
    pub line: Option<usize>,
    pub operation: String,
    pub size: [u32; 2],
    pub took: Duration,
}

thread_local! {
    static LOG: RefCell<Option<Vec<Timing>>> = const { RefCell::new(None) };
}

/// Run `work` and list every step that it computed on this thread, in order. What the
/// cache had is not there.
pub fn timed<T>(work: impl FnOnce() -> T) -> (T, Vec<Timing>) {
    let outer = LOG.replace(Some(Vec::new()));
    let result = work();
    (result, LOG.replace(outer).unwrap_or_default())
}

/// The first word of a text that is not needed further.
struct First(String);
impl Write for First {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let end = s.find(|c: char| !c.is_alphanumeric()).unwrap_or(s.len());
        self.0 += &s[..end];
        if end < s.len() {
            Err(std::fmt::Error)
        } else {
            Ok(())
        }
    }
}

pub(crate) fn note(stage: &Stage, size: [u32; 2], took: Duration) {
    LOG.with_borrow_mut(|log| {
        let Some(log) = log else { return };
        let mut operation = First(String::new());
        let _ = match stage.node.as_ref() {
            // One operation in name only.
            Node::ModelRead { read, .. } => {
                operation.0 += "Model";
                write!(operation, "{read:?}")
            }
            node => write!(operation, "{node:?}"),
        };
        let origin = stage.origin.as_ref();
        log.push(Timing {
            step: stage.name.to_string(),
            graph: origin.and_then(|o| o.graph.as_deref()).map(Into::into),
            line: origin.map(|o| o.line),
            operation: operation.0,
            size,
            took,
        });
    });
}
