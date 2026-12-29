use crate::VERSION;

/// `Node` and `File` add context; use [`Error::root`] to match the underlying cause.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidExtent,
    WrongLength,
    NonFinite,
    InvalidPeriod,
    InvalidClamp,
    InvalidParameter(&'static str),
    Composite(String),
    EmptyName,
    Duplicate(String),
    Unknown(String),
    NoTargets,
    Cycle(String),
    Syntax {
        line: usize,
        message: String,
    },
    /// The text needs a language version this build does not read.
    UnsupportedVersion {
        line: usize,
        version: u32,
    },
    /// A worker thread panicked while computing a chunk; the run failed cleanly.
    WorkerPanic,
    Node(Box<NodeError>),
    File {
        path: std::path::PathBuf,
        cause: Box<Error>,
    },
}

/// Machine-readable view of an error: the innermost cause plus location context.
/// Optional fields are `None` when the error does not carry them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorReport {
    /// Snake-case name of the innermost cause, e.g. `invalid_parameter` or `syntax`.
    pub kind: &'static str,
    /// Text of the innermost cause without location prefixes.
    pub message: String,
    /// The full location-aware message, as printed by default on the CLI.
    pub text: String,
    /// Binding path without anonymous stage numbers, e.g. `b` or `spring#v#veins`.
    pub node: Option<String>,
    /// Operation or graph call inside that binding, when applicable.
    pub call: Option<String>,
    /// Graph whose text `line` counts in; `None` means the document itself.
    pub graph: Option<String>,
    /// One-based source line when the source text is known.
    pub line: Option<usize>,
    /// Deepest file named in a [`Error::File`] wrapper.
    pub file: Option<String>,
}

impl ErrorReport {
    /// Build a report for an engine error, keeping the innermost cause and all
    /// available location context.
    pub fn from_error(error: &Error) -> Self {
        let mut report = Self::simple(error.kind(), error.detail());
        report.text = error.to_string();
        error.fill_report(&mut report);
        report
    }
    /// Build a report for errors outside [`Error`], such as CLI usage failures.
    pub fn simple(kind: &'static str, message: impl Into<String>) -> Self {
        let message = message.into();
        Self {
            kind,
            text: message.clone(),
            message,
            node: None,
            call: None,
            graph: None,
            line: None,
            file: None,
        }
    }
    /// One-line JSON object with a fixed field order: `kind`, `message`, `text`,
    /// `node`, `call`, `graph`, `line`, `file`. Missing values are `null`.
    pub fn to_json(&self) -> String {
        use std::fmt::Write as _;
        fn text(out: &mut String, value: &str) {
            out.push('"');
            for c in value.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    '\u{08}' => out.push_str("\\b"),
                    '\u{0c}' => out.push_str("\\f"),
                    c if (c as u32) < 0x20 => {
                        write!(out, "\\u{:04x}", c as u32).expect("string write");
                    }
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        fn string(out: &mut String, value: Option<&str>) {
            match value {
                Some(value) => text(out, value),
                None => out.push_str("null"),
            }
        }
        let mut out = String::from("{\"kind\":");
        text(&mut out, self.kind);
        out.push_str(",\"message\":");
        text(&mut out, &self.message);
        out.push_str(",\"text\":");
        text(&mut out, &self.text);
        out.push_str(",\"node\":");
        string(&mut out, self.node.as_deref());
        out.push_str(",\"call\":");
        string(&mut out, self.call.as_deref());
        out.push_str(",\"graph\":");
        string(&mut out, self.graph.as_deref());
        out.push_str(",\"line\":");
        match self.line {
            Some(line) => write!(out, "{line}").expect("string write"),
            None => out.push_str("null"),
        }
        out.push_str(",\"file\":");
        string(&mut out, self.file.as_deref());
        out.push('}');
        out
    }
}

/// Which node failed and where the text that defined it says so.
#[derive(Debug, PartialEq, Eq)]
pub struct NodeError {
    /// Binding path without anonymous stage numbers: `b`, or `spring#v#veins`
    /// for `veins` inside instance `v` inside instance `spring`.
    pub node: String,
    /// Operation or graph call within that binding, when written as one.
    pub call: Option<String>,
    /// Graph whose text `line` counts in; `None` means the document or patch itself.
    pub graph: Option<String>,
    /// `None` for nodes set through the Rust API.
    pub line: Option<usize>,
    pub cause: Error,
}

impl Error {
    /// The innermost cause, without node and file context.
    pub fn root(&self) -> &Self {
        match self {
            Self::Node(e) => e.cause.root(),
            Self::File { cause, .. } => cause.root(),
            _ => self,
        }
    }
    /// Stable snake_case name of the innermost cause, e.g. `invalid_parameter`.
    pub fn kind(&self) -> &'static str {
        self.root().kind_name()
    }
    fn kind_name(&self) -> &'static str {
        match self {
            Self::InvalidExtent => "invalid_extent",
            Self::WrongLength => "wrong_length",
            Self::NonFinite => "non_finite",
            Self::InvalidPeriod => "invalid_period",
            Self::InvalidClamp => "invalid_clamp",
            Self::InvalidParameter(_) => "invalid_parameter",
            Self::Composite(_) => "composite",
            Self::EmptyName => "empty_name",
            Self::Duplicate(_) => "duplicate",
            Self::Unknown(_) => "unknown",
            Self::NoTargets => "no_targets",
            Self::Cycle(_) => "cycle",
            Self::Syntax { .. } => "syntax",
            Self::UnsupportedVersion { .. } => "unsupported_version",
            Self::WorkerPanic => "worker_panic",
            Self::Node(e) => e.cause.kind_name(),
            Self::File { cause, .. } => cause.kind_name(),
        }
    }
    fn detail(&self) -> String {
        match self {
            Self::InvalidExtent => "invalid extent".into(),
            Self::WrongLength => "pixel count does not match dimensions".into(),
            Self::NonFinite => "nonfinite value".into(),
            Self::InvalidPeriod => "period must be nonzero".into(),
            Self::InvalidClamp => "clamp min must be <= max".into(),
            Self::InvalidParameter(message) => (*message).to_owned(),
            Self::Composite(message) => message.clone(),
            Self::EmptyName => "empty binding name".into(),
            Self::Duplicate(name) => format!("duplicate binding {name}"),
            Self::Unknown(name) => format!("unknown binding {name}"),
            Self::NoTargets => "no target bindings".into(),
            Self::Cycle(name) => format!("cycle through {name}"),
            Self::Syntax { message, .. } => message.clone(),
            Self::UnsupportedVersion { version, .. } => {
                format!("unsupported file version {version}; this build reads up to {VERSION}")
            }
            Self::WorkerPanic => "worker thread panicked".into(),
            Self::Node(e) => e.cause.detail(),
            Self::File { cause, .. } => cause.detail(),
        }
    }
    /// Machine-readable report for this error. [`Self::text`] keeps the CLI wording.
    pub fn report(&self) -> ErrorReport {
        ErrorReport::from_error(self)
    }
    fn fill_report(&self, report: &mut ErrorReport) {
        match self {
            Self::Node(e) => {
                if report.node.is_none() {
                    report.node = Some(e.node.clone());
                }
                if report.call.is_none() {
                    report.call = e.call.clone();
                }
                if report.graph.is_none() {
                    report.graph = e.graph.clone();
                }
                if report.line.is_none() {
                    report.line = e.line;
                }
                e.cause.fill_report(report);
            }
            Self::File { path, cause } => {
                // Walk inward so an imported file wins over the document that loaded it.
                report.file = Some(path.display().to_string());
                cause.fill_report(report);
            }
            Self::Syntax { line, .. } | Self::UnsupportedVersion { line, .. }
                if report.line.is_none() =>
            {
                report.line = Some(*line);
            }
            _ => {}
        }
    }
}

impl From<&Error> for ErrorReport {
    fn from(error: &Error) -> Self {
        Self::from_error(error)
    }
}

impl std::fmt::Display for NodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(line) = self.line {
            if let Some(graph) = &self.graph {
                write!(f, "@{graph} ")?;
            }
            write!(f, "line {line}, ")?;
        }
        f.write_str(&self.node)?;
        if let Some(call) = &self.call {
            write!(f, " ({call})")?;
        }
        write!(f, ": {}", self.cause)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Composite(message) => f.write_str(message),
            Self::InvalidParameter(message) => f.write_str(message),
            Self::Syntax { line, message } => write!(f, "line {line}: {message}"),
            Self::UnsupportedVersion { line, version } => write!(
                f,
                "line {line}: unsupported file version {version}; this build reads up to {VERSION}"
            ),
            Self::WorkerPanic => f.write_str("worker thread panicked"),
            Self::Node(e) => e.fmt(f),
            Self::File { path, cause } => write!(f, "{}: {cause}", path.display()),
            _ => write!(f, "{self:?}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Node(e) => Some(&e.cause),
            Self::File { cause, .. } => Some(cause.as_ref()),
            _ => None,
        }
    }
}
