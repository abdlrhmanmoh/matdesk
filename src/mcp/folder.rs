//! The one directory an agent works in. Every path is relative to it and is checked
//! again after links are resolved.
use crate::Result;
use std::{
    fs,
    io::Write as _,
    path::{Component, Path, PathBuf},
};

pub struct Folder {
    /// Canonical.
    root: PathBuf,
}

/// Graphs are short texts. Anything larger is not one.
const LARGEST: u64 = 1 << 20;
pub const EXPORTS: &str = "exports";

/// Plain names separated by slashes: no way up, no hidden files.
fn names(path: &str) -> Result<Vec<&str>> {
    let wrong = |why| format!("path {path:?}: {why}").into();
    if path.contains('\\') {
        return Err(wrong("put / between folders, not \\"));
    }
    let parts: Option<Vec<_>> = Path::new(path)
        .components()
        .map(|c| match c {
            Component::Normal(name) => name
                .to_str()
                .filter(|s| !s.starts_with('.') && !s.contains(':'))
                .filter(|s| !s.chars().any(char::is_control)),
            _ => None,
        })
        .collect();
    let parts = parts
        .filter(|p| !p.is_empty() && !path.ends_with('/'))
        .ok_or_else(|| {
            wrong("use a plain relative path inside the folder, such as stone.matdesk")
        })?;
    match parts.iter().find_map(|name| matdesk::refused(name)) {
        Some(why) => Err(wrong(why)),
        None => Ok(parts),
    }
}
fn graph(path: &str) -> Result<Vec<&str>> {
    let parts = names(path)?;
    let stem = parts.last().and_then(|n| n.strip_suffix(".matdesk"));
    match stem {
        Some(stem) if !stem.is_empty() => Ok(parts),
        _ => Err(format!("path {path:?}: graph files end in .matdesk").into()),
    }
}

impl Folder {
    pub fn new(path: &Path) -> Result<Self> {
        let root = path
            .canonicalize()
            .map_err(|e| format!("folder {}: {e}", matdesk::shown(path)))?;
        if !root.is_dir() {
            return Err(format!("folder {}: not a directory", matdesk::shown(path)).into());
        }
        Ok(Self { root })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    /// An existing file, wherever links lead inside the folder.
    pub fn file(&self, path: &str) -> Result<PathBuf> {
        self.root
            .join(names(path)?.join("/"))
            .canonicalize()
            .ok()
            .filter(|p| p.starts_with(&self.root) && p.is_file())
            .ok_or_else(|| format!("no file {path} in the folder").into())
    }
    /// An export that is there, by the name that its answer gave.
    pub fn exported(&self, path: &str) -> Result<PathBuf> {
        let parts = names(path)?;
        let inside = parts.first() == Some(&EXPORTS) && parts.len() == 2;
        let dir = self.root.join(parts.join("/")).canonicalize().ok();
        dir.filter(|p| inside && p.starts_with(&self.root) && p.is_dir())
            .ok_or_else(|| format!("no export {path}; maps is a number of pixels or an earlier export such as {EXPORTS}/crate-001").into())
    }
    pub fn read(&self, path: &str) -> Result<String> {
        graph(path)?;
        let file = self.file(path)?;
        if fs::metadata(&file)?.len() > LARGEST {
            return Err(format!("{path} is larger than 1 MiB").into());
        }
        // As the agent writes it, so that its edits find their place in a file from an editor
        // on Windows.
        let text = fs::read_to_string(file)?.replace("\r\n", "\n");
        Ok(text.trim_start_matches('\u{feff}').into())
    }
    pub fn exists(&self, path: &str) -> Result<bool> {
        Ok(self
            .root
            .join(graph(path)?.join("/"))
            .symlink_metadata()
            .is_ok())
    }
    /// Create the directories `parts` one by one, never through a link that leaves.
    fn directory(&self, parts: &[&str]) -> Result<PathBuf> {
        let mut dir = self.root.clone();
        for part in parts {
            let next = dir.join(part);
            match fs::create_dir(&next) {
                Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e.into()),
                _ => dir = next.canonicalize()?,
            }
            if !dir.starts_with(&self.root) || !dir.is_dir() {
                return Err(format!("{part} is not a directory inside the folder").into());
            }
        }
        Ok(dir)
    }
    pub fn prepare(&self, path: &str) -> Result<()> {
        let parts = graph(path)?;
        self.directory(&parts[..parts.len() - 1]).map(drop)
    }
    /// Replace or create a graph in one step, so that nobody reads half a file.
    pub fn write(&self, path: &str, source: &str) -> Result<()> {
        if source.len() as u64 > LARGEST {
            return Err("a graph is at most 1 MiB".into());
        }
        let parts = graph(path)?;
        let [dirs @ .., name] = parts.as_slice() else {
            return Err("expected a file name".into());
        };
        let dir = self.directory(dirs)?;
        let target = dir.join(name);
        if target
            .symlink_metadata()
            .is_ok_and(|m| !m.file_type().is_file())
        {
            return Err(format!("{path} is a link or a directory; choose another name").into());
        }
        let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
        let result = (|| {
            fs::File::create_new(&tmp)?.write_all(source.as_bytes())?;
            matdesk::replace(&tmp, &target)
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        Ok(result?)
    }
    /// Put a file that comes with a ready material beside the graph `path`. One that is
    /// there already stays as it is; the answer tells whether it was added.
    pub fn supply(&self, path: &str, name: &str, bytes: &[u8]) -> Result<bool> {
        let parts = graph(path)?;
        let inner: Vec<&str> = name.split('/').collect();
        let (file, inner) = inner.split_last().ok_or("expected a file name")?;
        let dirs = [&parts[..parts.len() - 1], inner].concat();
        let target = self.directory(&dirs)?.join(file);
        if target.symlink_metadata().is_ok() {
            return Ok(false);
        }
        fs::File::create_new(&target)?.write_all(bytes)?;
        Ok(true)
    }
    /// A new numbered directory for one export of `path`, on a model of the name `on` if
    /// there is one, and its name in the folder.
    pub fn export(&self, path: &str, on: Option<&str>) -> Result<(PathBuf, String)> {
        let parts = graph(path)?;
        let mut stem = parts.join("-").replace(".matdesk", "");
        if let Some(on) = on {
            stem += &format!("-{on}");
        }
        let dir = self.directory(&[EXPORTS])?;
        // After the highest number, so that a name never comes back with other content.
        let last = fs::read_dir(&dir)?
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                name.strip_prefix(&stem)?.strip_prefix('-')?.parse().ok()
            })
            .max()
            .unwrap_or(0u32);
        for number in last.saturating_add(1)..=last.saturating_add(100) {
            let name = format!("{stem}-{number:03}");
            match fs::create_dir(dir.join(&name)) {
                Ok(()) => return Ok((dir.join(&name), format!("{EXPORTS}/{name}"))),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(e.into()),
            }
        }
        Err("no free number for this export".into())
    }
    /// Graph files, models and export directories, sorted. Hidden entries and links are left out.
    pub fn list(&self) -> Vec<String> {
        const MOST: usize = 500;
        let mut found = vec![];
        let mut open = vec![(self.root.clone(), String::new(), 0)];
        while let Some((dir, prefix, depth)) = open.pop() {
            for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                let (Ok(name), Ok(kind)) = (entry.file_name().into_string(), entry.file_type())
                else {
                    continue;
                };
                if name.starts_with('.') || found.len() >= MOST {
                    continue;
                }
                let path = format!("{prefix}{name}");
                if kind.is_dir() && prefix == format!("{EXPORTS}/") {
                    found.push(path + "/");
                } else if kind.is_dir() && depth < 4 {
                    open.push((entry.path(), path + "/", depth + 1));
                } else if kind.is_file()
                    && (name.ends_with(".matdesk") || matdesk::Model::knows(&name))
                {
                    found.push(path);
                }
            }
        }
        found.sort();
        found
    }
}
