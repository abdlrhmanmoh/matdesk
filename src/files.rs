//! File names and paths that have to work on Windows as well.
use std::{
    fs, io,
    path::{Component, Path},
    time::Duration,
};

/// A path for people and agents to read. Windows resolves links to `\\?\C:\folder`, which few
/// programs open; `C:/folder` works in all of them, and in JSON and scripts without escapes.
pub fn shown(path: &Path) -> String {
    let text = path.display().to_string();
    match cfg!(windows) {
        true => plain(&text),
        false => text,
    }
}
fn plain(text: &str) -> String {
    let text = match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(text).into(),
    };
    text.replace('\\', "/")
}

/// Put a finished file in the place of another. Windows refuses that while a virus scanner or
/// an editor reads the old one, which is mostly over in a moment.
pub fn replace(from: &Path, to: &Path) -> io::Result<()> {
    const DENIED: i32 = 5;
    const SHARED: i32 = 32;
    // A third of a second at most. Uneven waits, so as not to keep step with a steady reader.
    for wait in 1..=24 {
        match fs::rename(from, to) {
            Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(DENIED | SHARED)) => {
                std::thread::sleep(Duration::from_millis(wait));
            }
            done => return done,
        }
    }
    let why = "another program has the file open, or it may not be changed";
    fs::rename(from, to).map_err(|e| io::Error::new(e.kind(), why))
}

/// Whether a path starts somewhere of its own instead of continuing from a folder. On Windows
/// `/x` and `C:x` do, although they are not absolute.
pub(crate) fn rooted(path: &Path) -> bool {
    path.has_root() || matches!(path.components().next(), Some(Component::Prefix(_)))
}

/// Why Windows would not make a file or folder of this name, or not the one that was meant.
/// Nothing on other systems.
pub fn refused(name: &str) -> Option<&'static str> {
    match cfg!(windows) {
        true => problem(name),
        false => None,
    }
}
fn problem(name: &str) -> Option<&'static str> {
    // Devices, with any ending: aux.png is the serial port.
    let stem = name.split('.').next().unwrap_or("").trim_end();
    let stem = stem.to_ascii_lowercase();
    let port = |kind| {
        let number = stem.strip_prefix(kind).unwrap_or("").chars();
        number.clone().count() == 1 && number.clone().all(|c| "123456789¹²³".contains(c))
    };
    if ["con", "prn", "aux", "nul", "conin$", "conout$"].contains(&stem.as_str())
        || port("com")
        || port("lpt")
    {
        return Some("Windows keeps this name for a device");
    }
    if name.contains(['<', '>', ':', '"', '|', '?', '*', '/', '\\']) {
        return Some("Windows allows none of < > : \" | ? * in a name");
    }
    if name.ends_with(['.', ' ']) {
        return Some("Windows drops a dot or space at the end of a name");
    }
    None
}

/// Two of these names that would be the same file. Case makes no difference on Windows.
pub fn repeated(names: &[String]) -> Option<&str> {
    let key = |name: &str| match cfg!(windows) {
        true => name.to_lowercase(),
        false => name.into(),
    };
    let mut seen = std::collections::HashSet::new();
    let mut names = names.iter().map(String::as_str);
    names.find(|name| !seen.insert(key(name)))
}

#[test]
fn names_that_windows_would_change() {
    for bad in [
        "aux",
        "CON.matdesk",
        "nul.a.b",
        "com1",
        "LPT9.png",
        "com¹",
        "con .png",
        "a.",
        "a ",
        "a?b",
        "a:b",
        "conin$",
    ] {
        assert!(problem(bad).is_some(), "{bad}");
    }
    for good in [
        "com",
        "com0",
        "com10",
        "console",
        "auxiliary.png",
        "طوب.matdesk",
        "a b",
    ] {
        assert_eq!(problem(good), None, "{good}");
    }
    assert_eq!(
        plain(r"\\?\C:\my folder\a.matdesk"),
        "C:/my folder/a.matdesk"
    );
    assert_eq!(plain(r"\\?\UNC\nas\art\a.png"), "//nas/art/a.png");
    let names = ["Wood", "wood", "Steel"].map(String::from);
    assert_eq!(repeated(&names).is_some(), cfg!(windows));
    assert!(!rooted(Path::new("../a.matdesk")) && rooted(Path::new("/a.matdesk")));
}
#[cfg(windows)]
#[test]
fn drives_are_rooted() {
    for path in [r"C:a.matdesk", r"C:\a", r"\a", "//nas/art/a"] {
        assert!(rooted(Path::new(path)), "{path}");
    }
}
