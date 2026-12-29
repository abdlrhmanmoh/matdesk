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
    Node(Box<NodeError>),
    File {
        path: std::path::PathBuf,
        cause: Box<Error>,
    },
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
