//! The same graph gives the same maps on any computer and any system. That holds only while
//! the engine uses its own sine, not the one of the system: see `src/mathlib.rs`.
use std::{fs, path::Path};

/// Methods of `f32` and `f64` whose last bits the standard leaves to the system, or whose
/// order of steps it leaves to the compiler.
const OPEN: [&str; 29] = [
    "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "sin_cos", "sinh", "cosh", "tanh",
    "asinh", "acosh", "atanh", "exp", "exp2", "exp_m1", "ln", "ln_1p", "log", "log2", "log10",
    "powf", "powi", "cbrt", "hypot", "gamma", "ln_gamma", "erf",
];

/// Calls of these methods in a source text, with the line.
fn calls(source: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (i, line) in source.lines().enumerate() {
        let code = line.split("//").next().unwrap();
        for (at, _) in code.match_indices(['.', ':']) {
            let rest = &code[at + 1..];
            let end = rest
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            let (name, after) = rest.split_at(end);
            let owner = code[..at].ends_with("f32:") || code[..at].ends_with("f64:");
            let method = code[at..].starts_with('.') && after.trim_start().starts_with('(');
            if (owner || method) && OPEN.contains(&name) {
                found.push((i + 1, name.to_owned()));
            }
        }
    }
    found
}

fn visit(folder: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            visit(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let source = fs::read_to_string(&path).unwrap();
            for (line, name) in calls(&source) {
                found.push(format!("{}:{line} {name}", path.display()));
            }
        }
    }
}

#[test]
fn no_result_comes_from_the_math_of_the_system() {
    assert_eq!(
        calls("let a = x.sin() + f64::hypot(a, b); // x.cos()").len(),
        2
    );
    assert_eq!(calls("xs.map(f32::exp)").len(), 1);
    assert!(calls("s.sin * y.m_sin() + sin(2.) + x.sqrt()").is_empty());
    let mut found = Vec::new();
    visit(Path::new("src"), &mut found);
    assert!(
        found.is_empty(),
        "The system's own math gives other bits on other computers. Use the function with \
         m_ in front, from src/mathlib.rs:\n{}",
        found.join("\n")
    );
}
