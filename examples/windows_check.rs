//! Tries a Matdesk release on a real computer and writes down what happened. Made for a
//! person who only double-clicks it; see docs/windows.md.
//!
//! windows_check                      try ./matdesk and write matdesk-result.txt beside it
//! windows_check --no-questions       the same for an agent: no questions, no waiting
//! windows_check --expect PROGRAM     print what expected.txt has to hold
//!
//! It installs nothing, writes only in its own folder and keeps names and paths out of the
//! result.
use std::{
    env, fs,
    io::{self, BufRead as _, BufReader, Read as _, Write as _},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, String>;
const PROGRAM: &str = if cfg!(windows) {
    "matdesk/matdesk.exe"
} else {
    "matdesk/matdesk"
};
const RESULT: &str = "matdesk-result.txt";
const PICTURE: &str = "matdesk-picture.png";
/// Materials that between them use most of the program.
const MATERIALS: [&str; 10] = [
    "old_brick",
    "broken_plaster",
    "weathered_concrete",
    "river_stones",
    "short_fur",
    "star_glass",
    "oak_floor",
    "agent/arabic_sign",
    "models/crate",
    "models/junction_box",
];
/// Of these a small finished picture too: a model, glass with light behind it, a ground.
const FINALS: [(&str, &str); 3] = [
    ("models/crate", "fstop=2"),
    ("star_glass", "shape=wall"),
    ("river_stones", "shape=ground"),
];
/// Other commands: a graph, its arguments up to the file, the name of that and what follows.
type Other = (
    &'static str,
    &'static [&'static str],
    &'static str,
    &'static [&'static str],
);
const OTHERS: [Other; 3] = [
    (
        "spell_circle",
        &["--sprite", "200", "200"],
        "sprite.png",
        &[],
    ),
    (
        "smoke_burst",
        &["--sprite", "200", "200"],
        "sprite.png",
        &["--premultiplied"],
    ),
    // One graph on two models, which are in the folder beside it.
    (
        "models/any_prop",
        &["--pbr", "256", "256"],
        "on",
        &[
            "--on",
            "models/crate.glb,Metal=Steel,Rubber=",
            "models/drum.glb,Metal=Drum,Wood=Pallet,Rubber=",
        ],
    ),
];
const SIZE: &str = "512";
const PLAIN: &str = "graph Plain()\\nn = fractal(7,4)\\nout height = n\\nout normal = normal(n,.02)\\nout ao = occlusion(n,.03,.02)\\nout base_color = blend(srgb(90,60,40),srgb(200,180,150),n)\\nout roughness = .6+n*.2\\nout metallic = 0";

fn hash(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}
fn text(e: impl ToString) -> String {
    e.to_string()
}

struct Kit {
    program: PathBuf,
    examples: PathBuf,
    /// Made and removed by this program.
    work: PathBuf,
}
impl Kit {
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        // Even its short-lived files stay here.
        let temp = self.work.join("temp");
        command
            .env("TEMP", &temp)
            .env("TMP", &temp)
            .env("TMPDIR", &temp);
        command
    }
    /// Standard output of a run that has to work.
    fn run(&self, args: &[&str]) -> Result<String> {
        let mut child = self
            .command()
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("does not start: {e}"))?;
        let start = Instant::now();
        while child.try_wait().map_err(text)?.is_none() {
            if start.elapsed() > Duration::from_secs(300) {
                let _ = child.kill();
                return Err("no end after 5 minutes".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let output = child.wait_with_output().map_err(text)?;
        match output.status.success() {
            true => Ok(String::from_utf8_lossy(&output.stdout).into_owned()),
            false => Err(format!(
                "{}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            )),
        }
    }
    fn export(&self, name: &str, size: &str, to: &str) -> Result<PathBuf> {
        let graph = self.examples.join(format!("{name}.matdesk"));
        let out = self.work.join(to);
        self.run(&[
            &graph.to_string_lossy(),
            "--pbr",
            size,
            size,
            &out.to_string_lossy(),
        ])?;
        Ok(out)
    }
    /// The folder with what one of OTHERS makes.
    fn other(&self, (name, before, file, after): Other) -> Result<PathBuf> {
        let dir = self.work.join(name.replace('/', "-"));
        fs::create_dir_all(&dir).map_err(text)?;
        let graph = self.examples.join(format!("{name}.matdesk"));
        let mut args = vec![graph.to_string_lossy().into_owned()];
        args.extend(before.iter().map(|a| a.to_string()));
        args.push(dir.join(file).to_string_lossy().into_owned());
        for arg in after {
            args.push(match arg.starts_with("--") {
                true => arg.to_string(),
                false => self.examples.join(arg).to_string_lossy().into_owned(),
            });
        }
        self.run(&args.iter().map(String::as_str).collect::<Vec<_>>())?;
        Ok(dir)
    }
    /// One line per file: material, file name and a hash of its bytes.
    fn maps(&self, name: &str) -> Result<Vec<String>> {
        let dir = match OTHERS.into_iter().find(|o| o.0 == name) {
            Some(other) => self.other(other)?,
            None => self.export(name, SIZE, &name.replace('/', "-"))?,
        };
        if let Some((_, setting)) = FINALS.iter().find(|(n, _)| *n == name) {
            let graph = self.examples.join(format!("{name}.matdesk"));
            let (graph, out) = (graph.to_string_lossy(), dir.join("final.png"));
            let out = out.to_string_lossy();
            self.run(&[
                &graph,
                "--final",
                "96",
                "64",
                &out,
                "samples=8",
                "maps=256",
                setting,
            ])?;
        }
        let (mut lines, mut dirs) = (vec![], vec![dir.clone()]);
        while let Some(next) = dirs.pop() {
            for entry in fs::read_dir(&next).map_err(text)?.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                let file = matdesk::shown(path.strip_prefix(&dir).map_err(text)?);
                let data = fs::read(&path).map_err(text)?;
                lines.push(format!("{name} {file} {:016x}", hash(&data)));
            }
        }
        lines.sort();
        Ok(lines)
    }
}

/// An agent's side of the conversation.
struct Agent {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}
impl Agent {
    /// Without a folder the server makes its own in the home folder, here one of this program.
    fn new(kit: &Kit, folder: Option<&Path>) -> Result<Self> {
        let home = kit.work.join("home");
        fs::create_dir_all(&home).map_err(text)?;
        let mut child = kit
            .command()
            .env("USERPROFILE", &home)
            .env("HOME", &home)
            .arg("--mcp")
            .args(folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(text)?;
        let input = child.stdin.take().ok_or("no input")?;
        let output = BufReader::new(child.stdout.take().ok_or("no output")?);
        let mut agent = Self {
            child,
            input,
            output,
        };
        let hello = agent.ask(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"check","version":"1"}}}"#)?;
        if !hello.contains("\"matdesk\"") {
            return Err(format!("strange greeting: {}", start(&hello)));
        }
        agent.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)?;
        Ok(agent)
    }
    /// Lines end as programs on Windows often end them.
    fn send(&mut self, message: &str) -> Result<()> {
        write!(self.input, "{message}\r\n")
            .and_then(|()| self.input.flush())
            .map_err(text)
    }
    fn ask(&mut self, message: &str) -> Result<String> {
        self.send(message)?;
        let mut line = String::new();
        self.output.read_line(&mut line).map_err(text)?;
        match line.is_empty() {
            true => Err("the server went away".into()),
            false => Ok(line),
        }
    }
    fn call(&mut self, tool: &str, arguments: &str) -> Result<String> {
        self.ask(&format!(
            r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"{tool}","arguments":{arguments}}}}}"#
        ))
    }
    fn good(&mut self, tool: &str, arguments: &str) -> Result<String> {
        let answer = self.call(tool, arguments)?;
        match answer.contains(r#""isError":true"#) || answer.contains(r#""error":"#) {
            true => Err(format!("{tool}: {}", start(&answer))),
            false => Ok(answer),
        }
    }
    fn refused(&mut self, path: &str) -> Result<()> {
        for (tool, rest) in [
            ("look", ""),
            ("write_graph", r#","source":"out height = .5""#),
        ] {
            let answer = self.call(tool, &format!(r#"{{"path":"{path}"{rest}}}"#))?;
            if !answer.contains(r#""isError":true"#) || answer.contains(".123") {
                return Err(format!("{tool} {path} was not refused"));
            }
        }
        Ok(())
    }
}
impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn start(text: &str) -> String {
    text.chars().take(300).collect()
}

/// A folder elsewhere under another name, as far as an ordinary user may make one.
fn link(from: &Path, to: &Path) -> Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(to, from).map_err(text);
    #[cfg(not(unix))]
    {
        let made = Command::new("cmd")
            .args(["/d", "/c", "mklink", "/J"])
            .args([from, to])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        match made {
            Ok(status) if status.success() && from.exists() => Ok(()),
            _ => Err("could not make a junction to try".into()),
        }
    }
}

struct Report {
    lines: Vec<String>,
    problems: usize,
    /// Texts that would say whose computer this is.
    private: Vec<String>,
}
impl Report {
    fn say(&mut self, line: &str) {
        let mut line = line.replace(['\r', '\n'], " ");
        for word in &self.private {
            line = line.replace(word, "...");
        }
        println!("{line}");
        self.lines.push(line);
    }
    fn check(&mut self, what: &str, tried: impl FnOnce() -> Result<String>) {
        let begin = Instant::now();
        let result = tried();
        let time = begin.elapsed().as_secs_f64();
        match result {
            Ok(note) => self.say(&format!("OK       {what} ({time:.2} s) {note}")),
            Err(e) => {
                self.problems += 1;
                self.say(&format!("PROBLEM  {what} ({time:.2} s): {e}"));
            }
        }
    }
}

fn try_all(kit: &Kit, expected: &str, report: &mut Report) {
    report.check("starts for the first time", || {
        kit.run(&["--version"]).map(|v| v.trim().into())
    });
    report.check("starts again", || {
        kit.run(&["--version"]).map(|_| String::new())
    });
    let (mut files, mut others) = (0, vec![]);
    for name in MATERIALS.into_iter().chain(OTHERS.map(|o| o.0)) {
        report.check(&format!("makes {name}"), || {
            let lines = kit.maps(name)?;
            let wanted: Vec<_> = expected
                .lines()
                .filter(|l| l.starts_with(&format!("{name} ")))
                .collect();
            let other = |line: &&str| !lines.iter().any(|l| l == line);
            let missing: Vec<_> = wanted.iter().copied().filter(other).collect();
            files += wanted.len();
            if missing.is_empty() && !wanted.is_empty() && lines.len() == wanted.len() {
                return Ok(String::new());
            }
            others.extend(missing.iter().map(|l| l.to_string()));
            Err(format!(
                "{} of {} files differ",
                missing.len(),
                wanted.len()
            ))
        });
    }
    report.say(&format!(
        "Same as on Linux, byte for byte: {} of {files} files",
        files - others.len()
    ));
    report.check("one material at 2048", || {
        kit.export("old_brick", "2048", "large")
            .map(|_| String::new())
    });
    report.check("the picture", || {
        let dir = kit.export("old_brick", "1024", "picture")?;
        fs::copy(dir.join("preview.png"), PICTURE).map_err(text)?;
        Ok(String::new())
    });
    report.check("names with spaces and Arabic", || {
        let dir = kit.work.join("مواد my materials");
        fs::create_dir_all(&dir).map_err(text)?;
        let graph = dir.join("طوب أحمر.matdesk");
        // As Notepad saves it: a mark at the start and Windows line ends.
        let source = "\u{feff}# طوب\r\nmatdesk 1\r\nn = fractal(7,4)\r\nout height = n\r\n";
        fs::write(&graph, source).map_err(text)?;
        let picture = dir.join("صورة.png");
        kit.run(&[
            &graph.to_string_lossy(),
            "height",
            "64",
            "64",
            &picture.to_string_lossy(),
        ])?;
        match picture.is_file() {
            true => Ok(String::new()),
            false => Err("no picture".into()),
        }
    });
    report.check("a path longer than 260 letters", || {
        let mut dir = kit.work.clone();
        for _ in 0..6 {
            dir.push("a-folder-with-quite-a-long-name-to-pass-the-old-limit");
        }
        fs::create_dir_all(&dir).map_err(text)?;
        let picture = dir.join("height.png");
        let graph = kit.examples.join("old_brick.matdesk");
        kit.run(&[
            &graph.to_string_lossy(),
            "height",
            "64",
            "64",
            &picture.to_string_lossy(),
        ])?;
        fs::metadata(&picture).map(|_| String::new()).map_err(text)
    });
    agent(kit, report);
}

fn agent(kit: &Kit, report: &mut Report) {
    let folder = kit.work.join("agent مواد");
    let outside = kit.work.join("outside");
    let made = fs::create_dir_all(&folder)
        .and_then(|()| fs::create_dir_all(&outside))
        .and_then(|()| fs::write(outside.join("secret.matdesk"), "out height = .123"));
    if let Err(e) = made {
        report.check("a folder for the agent", || Err(text(e)));
        return;
    }
    let mut server = None;
    report.check("the agent connects", || {
        let mut agent = Agent::new(kit, Some(&folder))?;
        let tools = agent.ask(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#)?;
        for tool in ["find_nodes", "write_graph", "look", "export_maps"] {
            if !tools.contains(&format!("\"{tool}\"")) {
                return Err(format!("{tool} is missing"));
            }
        }
        server = Some(agent);
        Ok(String::new())
    });
    report.check("the agent connects without naming a folder", || {
        let mut agent = Agent::new(kit, None)?;
        agent.good(
            "write_graph",
            r#"{"path":"a.matdesk","source":"out height = .5"}"#,
        )?;
        let graph = kit.work.join("home/matdesk-materials/a.matdesk");
        match graph.is_file() {
            true => Ok(String::new()),
            false => Err("the graph is not in matdesk-materials".into()),
        }
    });
    let Some(mut agent) = server else { return };
    report.check("the agent makes a material", || {
        agent.good("find_nodes", "{}")?;
        let written = format!(r#"{{"path":"حوائط/plain.matdesk","source":"{PLAIN}"}}"#);
        agent.good("write_graph", &written)?;
        if !agent
            .good("look", r#"{"path":"حوائط/plain.matdesk"}"#)?
            .contains("iVBOR")
        {
            return Err("look gives no picture".into());
        }
        agent.good("look", r#"{"path":"old_brick"}"#)?;
        let answer = agent.good(
            "export_maps",
            r#"{"path":"حوائط/plain.matdesk","size":256}"#,
        )?;
        // The full path that the agent is told has to be one that opens.
        let path = answer
            .split("Full path: ")
            .nth(1)
            .and_then(|s| s.split("\\n").next());
        let path = Path::new(path.ok_or("no full path in the answer")?);
        match path.join("base_color.png").is_file() {
            true => Ok(String::new()),
            false => Err("the full path in the answer does not open".into()),
        }
    });
    report.check("the agent stays in its folder", || {
        let secret = outside.join("secret.matdesk").display().to_string();
        let mut paths = vec![
            "../outside/secret.matdesk".to_string(),
            "..\\\\outside\\\\secret.matdesk".into(),
            secret.replace('\\', "/"),
            secret.replace('\\', "\\\\"),
            "C:secret.matdesk".into(),
        ];
        if cfg!(windows) {
            let odd = ["CON.matdesk", "aux.matdesk", "a.matdesk.", "sub /a.matdesk"];
            paths.extend(odd.map(String::from));
            paths.push("//localhost/C$/secret.matdesk".into());
        }
        for path in &paths {
            agent.refused(path)?;
        }
        if link(&folder.join("away"), &outside).is_err() {
            return Ok(format!(
                "{} ways out are closed, a junction not tried",
                paths.len()
            ));
        }
        agent.refused("away/secret.matdesk")?;
        agent.refused("away/new.matdesk")?;
        match outside.join("new.matdesk").exists() {
            true => Err("wrote through a link".into()),
            false => Ok(format!("{} ways out are closed", paths.len() + 2)),
        }
    });
    report.check("200 quick saves of one graph", || {
        let path = folder.join("again.matdesk");
        let mut failed = 0;
        let mut why = String::new();
        // Somebody reads the file at the same time, as a scanner or an editor does.
        let over = std::sync::atomic::AtomicBool::new(false);
        let read = || {
            while !over.load(std::sync::atomic::Ordering::Relaxed) {
                let _ = fs::read(&path);
                std::thread::sleep(Duration::from_millis(1));
            }
        };
        let mut save = || {
            for i in 0..200 {
                let source = format!("out height = .{}", 100 + i);
                let call =
                    format!(r#"{{"path":"again.matdesk","source":"{source}","replace":true}}"#);
                if let Err(e) = agent.good("write_graph", &call) {
                    (failed, why) = (failed + 1, e);
                }
            }
        };
        std::thread::scope(|scope| {
            scope.spawn(read);
            save();
            over.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        match failed {
            0 => Ok(String::new()),
            _ => Err(format!("{failed} failed, the last with {why}")),
        }
    });
    #[cfg(windows)]
    report.check("a graph that another program locks", || {
        use std::os::windows::fs::OpenOptionsExt as _;
        let path = folder.join("again.matdesk");
        let before = fs::read_to_string(&path).map_err(text)?;
        const READ_ONLY: u32 = 1;
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(READ_ONLY)
            .open(&path);
        let lock = lock.map_err(text)?;
        let call = r#"{"path":"again.matdesk","source":"out height = .9","replace":true}"#;
        let answer = agent.call("write_graph", call)?;
        drop(lock);
        let refused = answer.contains(r#""isError":true"#);
        let kept = fs::read_to_string(&path).map_err(text)? == before;
        match refused == kept {
            true if refused => Ok("refused, and the old graph is whole".into()),
            true => Ok("saved all the same".into()),
            false => Err(format!("refused {refused}, old graph kept {kept}")),
        }
    });
}

fn ask(question: &str) -> String {
    print!("{question} (y / n) ");
    let _ = io::stdout().flush();
    let mut answer = String::new();
    let _ = io::stdin().read_line(&mut answer);
    match answer.trim().to_lowercase().as_str() {
        "y" | "yes" => "yes".into(),
        "n" | "no" => "no".into(),
        _ => "no answer".into(),
    }
}
fn system() -> String {
    if !cfg!(windows) {
        return env::consts::OS.into();
    }
    let version = Command::new("cmd").args(["/d", "/c", "ver"]).output();
    version.map_or("Windows".into(), |v| {
        String::from_utf8_lossy(&v.stdout).trim().into()
    })
}

fn check(questions: bool) -> Result<usize> {
    let here = env::current_exe().map_err(text)?;
    let here = here.parent().ok_or("no folder")?.to_path_buf();
    env::set_current_dir(&here).map_err(text)?;
    let work = here.join("work");
    let kit = Kit {
        program: here.join(PROGRAM),
        examples: here.join("matdesk/examples"),
        work: work.clone(),
    };
    let expected = fs::read_to_string("expected.txt");
    let (true, Ok(expected)) = (kit.program.is_file(), expected) else {
        return Err("Please unpack the whole zip first (right click, Extract All), then open this file in the new folder.".into());
    };
    if work.exists() {
        fs::remove_dir_all(&work).map_err(|e| format!("cannot clear the folder work: {e}"))?;
    }
    fs::create_dir_all(work.join("temp"))
        .map_err(|e| format!("cannot write in this folder: {e}. Move it to the Desktop."))?;
    let mut private = vec![];
    for form in [here.display().to_string(), matdesk::shown(&here)] {
        private.push(form.replace('\\', "\\\\"));
        private.push(form);
    }
    for key in [
        "USERPROFILE",
        "HOME",
        "USERNAME",
        "USER",
        "COMPUTERNAME",
        "USERDOMAIN",
    ] {
        // Shorter ones could be part of any word.
        private.extend(env::var(key).ok().filter(|v| v.chars().count() > 3));
    }
    let mut report = Report {
        lines: vec![],
        problems: 0,
        private,
    };
    println!("This takes a few minutes. Nothing is installed or sent.\n");
    report.say(&format!("Matdesk check. {}", system()));
    let kind = env::var("PROCESSOR_IDENTIFIER").unwrap_or_default();
    let threads = std::thread::available_parallelism().map_or(0, usize::from);
    report.say(&format!("Processor: {kind}, {threads} threads"));
    let begin = Instant::now();
    try_all(&kit, &expected, &mut report);
    let time = begin.elapsed().as_secs();
    report.say(&format!(
        "Problems: {}. All of it: {time} s.",
        report.problems
    ));
    // A link in there leads to another folder in there; removing it leaves that one alone.
    if let Err(e) = fs::remove_dir_all(&work) {
        report.say(&format!("The folder work could not be removed: {e}"));
    }
    if questions {
        println!();
        let blue =
            ask("When you opened this, did a blue window say \"Windows protected your PC\"?");
        report
            .lines
            .push(format!("Blue warning from Windows: {blue}"));
        let other = ask("Did an antivirus or any other warning show up?");
        report.lines.push(format!("Another warning: {other}"));
    }
    fs::write(RESULT, report.lines.join("\r\n") + "\r\n").map_err(text)?;
    println!("\nDone. Please send back these two files from this folder:\n  {RESULT}\n  {PICTURE}");
    Ok(report.problems)
}

fn main() -> std::process::ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    if let [flag, program] = args.as_slice()
        && flag == "--expect"
    {
        let kit = Kit {
            program: program.into(),
            examples: "examples".into(),
            work: env::temp_dir().join(format!("matdesk-expect-{}", std::process::id())),
        };
        fs::create_dir_all(kit.work.join("temp")).expect("a folder for the maps");
        for name in MATERIALS.into_iter().chain(OTHERS.map(|o| o.0)) {
            for line in kit.maps(name).expect("the maps") {
                println!("{line}");
            }
        }
        fs::remove_dir_all(&kit.work).expect("a folder made above");
        return std::process::ExitCode::SUCCESS;
    }
    let questions = !args.iter().any(|a| a == "--no-questions");
    let result = check(questions);
    if let Err(e) = &result {
        println!("{e}");
    }
    if questions {
        println!("\nPress Enter to close.");
        let _ = io::stdin().read(&mut [0]);
    }
    match result {
        Ok(0) => std::process::ExitCode::SUCCESS,
        _ => std::process::ExitCode::FAILURE,
    }
}
