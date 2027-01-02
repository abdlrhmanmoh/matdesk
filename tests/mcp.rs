//! Drives the real process the way a client does.
use matdesk::Session;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

struct Client {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}
impl Client {
    fn new(folder: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .arg("--mcp")
            .arg(folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        Self {
            input: child.stdin.take(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
        }
    }
    fn send(&mut self, line: &str) {
        writeln!(self.input.as_mut().unwrap(), "{line}").unwrap();
    }
    fn read(&mut self) -> String {
        let mut line = String::new();
        assert!(self.output.read_line(&mut line).unwrap() > 0, "no answer");
        line
    }
    fn ask(&mut self, line: &str) -> String {
        self.send(line);
        self.read()
    }
    /// One call in the revision without a handshake.
    fn call(&mut self, tool: &str, arguments: &str) -> String {
        self.ask(&format!(
            r#"{{"jsonrpc":"2.0","id":"c","method":"tools/call","params":{{"name":"{tool}","arguments":{arguments},{META}}}}}"#
        ))
    }
    fn good(&mut self, tool: &str, arguments: &str) -> String {
        let answer = self.call(tool, arguments);
        assert!(
            answer.contains(r#""isError":false"#),
            "{arguments}: {answer}"
        );
        answer
    }
    fn bad(&mut self, tool: &str, arguments: &str) -> String {
        let answer = self.call(tool, arguments);
        assert!(
            answer.contains(r#""isError":true"#),
            "{arguments}: {answer}"
        );
        answer
    }
    /// Closing the input ends the server.
    fn close(mut self) {
        drop(self.input.take());
        assert!(self.child.wait().unwrap().success());
    }
}

const META: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}"#;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("matdesk-mcp-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("work")).unwrap();
    dir.canonicalize().unwrap()
}

#[test]
fn both_protocol_eras_are_served() {
    let dir = folder("eras");
    let mut c = Client::new(&dir.join("work"));
    // Nothing is assumed before the client says what it speaks.
    let answer = c.ask(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    assert!(answer.contains("-32602") && answer.contains("initialize"));

    let answer = c.ask(&format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"server/discover","params":{{{META}}}}}"#
    ));
    for part in [
        r#""id":2"#,
        r#""supportedVersions":["2026-07-28"]"#,
        r#""resultType":"complete""#,
        r#""tools":{}"#,
        r#""ttlMs""#,
        r#""cacheScope":"public""#,
        r#""io.modelcontextprotocol/serverInfo":{"name":"matdesk""#,
    ] {
        assert!(answer.contains(part), "{part}: {answer}");
    }
    let listed = c.ask(&format!(
        r#"{{"jsonrpc":"2.0","id":"l","method":"tools/list","params":{{{META}}}}}"#
    ));
    for tool in ["find_nodes", "write_graph", "look", "export_maps"] {
        assert!(listed.contains(&format!(r#""name":"{tool}""#)));
    }
    let other = META.replace("2026-07-28", "2099-01-01");
    let answer = c.ask(&format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"tools/list","params":{{{other}}}}}"#
    ));
    assert!(answer.contains("-32022") && answer.contains(r#""supported":["2026-07-28"]"#));
    let partial = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}"#;
    let answer = c.ask(&format!(
        r#"{{"jsonrpc":"2.0","id":4,"method":"tools/list","params":{{{partial}}}}}"#
    ));
    assert!(answer.contains("-32602"));

    // The handshake: a known revision is kept, an unknown one gets the newest.
    let hello = |v: &str| {
        format!(
            r#"{{"jsonrpc":"2.0","id":5,"method":"initialize","params":{{"protocolVersion":"{v}","capabilities":{{}},"clientInfo":{{"name":"t","version":"0"}}}}}}"#
        )
    };
    assert!(
        c.ask(&hello("2025-06-18"))
            .contains(r#""protocolVersion":"2025-06-18""#)
    );
    assert!(
        c.ask(&hello("1999-01-01"))
            .contains(r#""protocolVersion":"2025-11-25""#)
    );
    c.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    let answer = c.ask(r#"{"jsonrpc":"2.0","id":6,"method":"tools/list"}"#);
    assert!(answer.contains("find_nodes") && !answer.contains("resultType"));
    assert_eq!(
        c.ask(r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#).trim(),
        r#"{"jsonrpc":"2.0","id":7,"result":{}}"#
    );

    // Bad messages are answered and do not end the session.
    assert!(c.ask("{oops").contains("-32700"));
    assert!(c.ask("[]").contains("-32600"));
    assert!(
        c.ask(r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#)
            .contains("-32600")
    );
    let long = format!(
        r#"{{"jsonrpc":"2.0","id":8,"method":"{}"}}"#,
        "x".repeat(5 << 20)
    );
    assert!(c.ask(&long).contains("larger than 4 MiB"));
    assert!(
        c.ask(r#"{"jsonrpc":"2.0","id":9,"method":"no/such"}"#)
            .contains("-32601")
    );
    assert!(
        c.ask(r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"rm"}}"#)
            .contains("Unknown tool: rm")
    );
    // A cancelled call that is still waiting is dropped without an answer.
    c.send(r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"find_nodes"}}"#);
    c.send(r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":99}}"#);
    c.send(r#"{"jsonrpc":"2.0","id":12,"method":"ping"}"#);
    assert!(c.read().contains(r#""id":11"#));
    assert!(c.read().contains(r#""id":12"#));
    c.close();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn find_nodes_covers_everything_the_program_has() {
    let dir = folder("find");
    let mut c = Client::new(&dir.join("work"));
    let all = c.good("find_nodes", "{}");
    for entry in matdesk::discovery::nodes("") {
        assert!(all.contains(entry.name), "{}", entry.name);
        let one = c.good("find_nodes", &format!(r#"{{"query":"{}"}}"#, entry.name));
        assert!(one.contains("result"), "{}: {one}", entry.name);
    }
    assert!(
        c.good("find_nodes", r#"{"query":"brick courses"}"#)
            .contains("@Bricks(")
    );
    assert!(
        c.good("find_nodes", r#"{"query":"zzz"}"#)
            .contains("Nothing matches")
    );
    // Older nodes name their successor, and a plain word finds more than the node of that name.
    for (query, answer) in [
        ("fabric", "Cloth is the natural-looking successor"),
        ("rust", "See also @RustBloom("),
        ("rust", "Complete material rusting_paint"),
        ("wood", "oak_floor"),
        ("oak_floor", "graph OakFloor("),
    ] {
        let text = c.good("find_nodes", &format!(r#"{{"query":"{query}"}}"#));
        assert!(text.contains(answer), "{query}: {text}");
    }
    // A material fetched by name can be saved as it came.
    // The finer knitting comes before its alternative.
    for (query, first, second) in [
        ("knit", "@CableKnit(", "@AranKnit("),
        ("cable knit", "@CableKnit(", "@AranKnit("),
        ("sweater", " cable_sweater:", " aran_sweater:"),
        ("knit", " cable_sweater:", " aran_sweater:"),
        ("", " cable_sweater:", " aran_sweater:"),
    ] {
        let text = c.good("find_nodes", &format!(r#"{{"query":"{query}"}}"#));
        let [first, second] = [first, second].map(|name| text.find(name).unwrap());
        assert!(first < second, "{query}");
    }
    let answer = c.good("find_nodes", r#"{"query":"blue_denim"}"#);
    let text = &answer[answer.find("# Even blue").unwrap()..];
    let source = &text[..text.find("metallic = 0").unwrap() + 12];
    let rest = text[source.len()..].split('"').next().unwrap();
    assert!(rest.replace("\\n", "").is_empty(), "{rest}");
    c.good(
        "write_graph",
        &format!(r#"{{"path":"blue_denim.matdesk","source":"{source}"}}"#),
    );
    // Finished materials go inside another one, as the guide shows.
    for name in ["brick_wall", "rusting_paint"] {
        let answer = c.good("find_nodes", &format!(r#"{{"query":"{name}"}}"#));
        let start = answer.find("complete material:\\n").unwrap() + 20;
        let source = answer[start..].split(r#""}"#).next().unwrap();
        c.good(
            "write_graph",
            &format!(r#"{{"path":"{name}.matdesk","source":"{source}"}}"#),
        );
    }
    let wall = include_str!("../src/mcp/guide.md")
        .split("```\n")
        .find(|b| b.contains("StainedWall"))
        .unwrap();
    let wall = wall.replace('"', r#"\""#).replace('\n', r"\n");
    c.good(
        "write_graph",
        &format!(r#"{{"path":"stained_wall.matdesk","source":"{wall}"}}"#),
    );
    assert!(
        c.good(
            "look",
            r#"{"path":"stained_wall.matdesk","size":128,"set":{"rust":0.8}}"#
        )
        .contains("image/png")
    );
    // The best material of its subject comes first.
    for (query, best) in [
        ("brick wall", "brick_wall"),
        ("terracotta", "terracotta_floor"),
    ] {
        let text = c.good("find_nodes", &format!(r#"{{"query":"{query}"}}"#));
        let listed = text.split("to get the text:").nth(1).unwrap();
        assert!(
            listed
                .trim_start_matches("\\n")
                .trim_start()
                .starts_with(best),
            "{listed}"
        );
    }
    // The guide names every bundled graph, so that an agent knows what is ready.
    let guide = include_str!("../src/mcp/guide.md");
    for entry in matdesk::discovery::nodes("@") {
        let known = guide.contains(entry.name.trim_start_matches('@'));
        assert!(known, "{} is missing in src/mcp/guide.md", entry.name);
    }
    c.close();
    fs::remove_dir_all(dir).unwrap();
}

const PLAIN: &str = r"graph Plain(level=.5)\nh = noise(3,8)*$level\nout height = h\nout normal = normal(h,.02)\nout ao = ao(h,.02)\nout base_color = rgb(.2,.1,.05)\nout roughness = h\nout metallic = 0\n";

#[test]
fn a_material_is_written_changed_seen_and_exported() {
    let dir = folder("loop");
    let work = dir.join("work");
    let mut c = Client::new(&work);
    assert!(c.good("look", "{}").contains("no graphs yet"));

    // Nothing broken is saved.
    let answer = c.bad(
        "write_graph",
        r#"{"path":"a.matdesk","source":"b=1\na=nosie(1,2)"}"#,
    );
    assert!(
        answer.contains("Not saved") && answer.contains("line 2"),
        "{answer}"
    );
    assert!(!work.join("a.matdesk").exists());
    let answer = c.good(
        "write_graph",
        r#"{"path":"a.matdesk","source":"a=noise(1,4)|smoothstep(2,3)\nout height=a*.5"}"#,
    );
    assert!(
        answer.contains("warning: line 1, a (smoothstep)"),
        "{answer}"
    );
    assert!(answer.contains("Still missing for a material"));
    assert!(
        c.bad("look", r#"{"path":"a.matdesk"}"#)
            .contains("still misses")
    );

    let write = format!(r#"{{"path":"set/plain.matdesk","source":"{PLAIN}"}}"#);
    c.good("write_graph", &write);
    let file = work.join("set/plain.matdesk");
    let saved = fs::read_to_string(&file).unwrap();
    assert!(c.bad("write_graph", &write).contains("replace=true"));
    c.good(
        "write_graph",
        &write.replace("\"path\"", "\"replace\":true,\"path\""),
    );
    for (edit, reason) in [
        (r#"[{"old":"absent","new":"x"}]"#, "occurs 0 times"),
        (r#"[{"old":"out ","new":""}]"#, "occurs 6 times"),
        (
            r#"[{"old":"metallic = 0","new":"metallic = 1"},{"old":"noise(","new":"nosie("}]"#,
            "Not saved",
        ),
    ] {
        let edits = format!(r#"{{"path":"set/plain.matdesk","edits":{edit}}}"#);
        let answer = c.bad("write_graph", &edits);
        assert!(answer.contains(reason), "{answer}");
        assert_eq!(fs::read_to_string(&file).unwrap(), saved);
    }
    c.good(
        "write_graph",
        r#"{"path":"set/plain.matdesk","edits":[{"old":"metallic = 0","new":"metallic = 1"}]}"#,
    );
    assert!(
        c.good("look", r#"{"path":"set/plain.matdesk","view":"source"}"#)
            .contains("metallic = 1")
    );

    // A change made by the person outside the server is seen at once.
    let mine = fs::read_to_string(&file)
        .unwrap()
        .replace("level=.5", "level=.4");
    fs::write(&file, mine).unwrap();
    assert!(
        c.good("look", r#"{"path":"set/plain.matdesk","view":"source"}"#)
            .contains("level=.4")
    );

    for look in [
        "",
        r#","view":"sphere","size":256"#,
        r#","view":"cube","size":128"#,
        r#","view":"tiled","size":128"#,
        r#","view":"steps""#,
        r#","view":"flat","zoom":4,"center":[0,1]"#,
        r#","step":"h","zoom":8"#,
        r#","step":"normal","set":{"level":0.9}"#,
    ] {
        let answer = c.good("look", &format!(r#"{{"path":"set/plain.matdesk"{look}}}"#));
        assert!(answer.contains(r#""type":"image","data":"iVBOR"#), "{look}");
        assert!(answer.len() < 1_000_000);
    }
    for (look, reason) in [
        (
            r#""step":"nothing""#,
            "no step nothing; there are h, height",
        ),
        (r#""zoom":3"#, "zoom works with"),
        (r#""size":5000"#, "128 to 1024"),
        (r#""set":{"levle":1}"#, "levle"),
        (r#""set":{"level":"1"}"#, "expected finite number for level"),
        (r#""veiw":"quad""#, "unknown argument veiw"),
        (
            r#""view":"flat","displacement":2"#,
            "displacement works with",
        ),
        (r#""view":"sphere","detail":9"#, "detail is 0.25..=4"),
        (r#""view":"quad","step":"h""#, "either"),
        (r#""center":[2,0]"#, "from 0 to 1"),
    ] {
        let answer = c.bad("look", &format!(r#"{{"path":"set/plain.matdesk",{look}}}"#));
        assert!(answer.contains(reason), "{look}: {answer}");
    }

    // Files of the folder and words from outside.
    fs::write(
        work.join("sign.svg"),
        "<svg viewBox='0 0 1 1'><circle r='.2'/></svg>",
    )
    .unwrap();
    fs::write(dir.join("out.svg"), "<svg/>").unwrap();
    let sign = r#"{"path":"sign.matdesk","source":"graph S(words: text = \"A\")\nout a = max(text($words),svg(\"sign.svg\"))"}"#;
    c.good("write_graph", sign);
    let look = |words: &str| {
        format!(r#"{{"path":"sign.matdesk","step":"a","set":{{"words":"{words}"}}}}"#)
    };
    let pictures = ["A", "47", "B \\\"C\\\"\\nD", "f(x)"].map(|w| c.good("look", &look(w)));
    assert!((1..4).all(|i| pictures[i] != pictures[0]));
    let answer = c.bad(
        "write_graph",
        r#"{"path":"b.matdesk","source":"a = svg(\"../out.svg\")"}"#,
    );
    assert!(answer.contains("no such file"), "{answer}");
    fs::remove_file(work.join("sign.matdesk")).unwrap();

    // An export holds every file that its graph needs, in the same places.
    c.good(
        "write_graph",
        r#"{"path":"parts/grit.matdesk","source":"graph Grit()\nout x = noise(4,9)"}"#,
    );
    let uses = PLAIN.replace(
        "graph Plain(level=.5)",
        r#"graph Uses(level=.5)\nimport \"parts/grit.matdesk\""#,
    );
    let uses = uses.replace("noise(3,8)", "@Grit()") + "out transmission = .8\\n";
    c.good(
        "write_graph",
        &format!(r#"{{"path":"uses.matdesk","source":"{uses}"}}"#),
    );
    let answer = c.good("export_maps", r#"{"path":"uses.matdesk","size":16}"#);
    assert!(answer.contains("source/uses.matdesk"), "{answer}");
    let copy = work.join("exports/uses-001");
    assert!(copy.join("preview_backlit.png").is_file());
    Session::default()
        .load(copy.join("source/uses.matdesk"))
        .unwrap();
    // Glass is lit from the front unless asked, and the answer says what else there is.
    let look = |light: &str| format!(r#"{{"path":"uses.matdesk","size":128{light}}}"#);
    let front = c.good("look", &look(""));
    assert!(front.contains("light=behind shows"), "{front}");
    assert_ne!(front, c.good("look", &look(r#","light":"behind""#)));
    assert!(
        c.bad("look", &look(r#","light":"above""#))
            .contains("front, behind, even or chart")
    );
    // A photo gives its colors as graph text. This one is a picture that was exported.
    fs::copy(copy.join("base_color.png"), work.join("photo.png")).unwrap();
    let answer = c.good("look", r#"{"path":"photo.png","colors":3}"#);
    assert!(
        answer.contains("mean srgb(") && answer.contains("%"),
        "{answer}"
    );
    assert!(
        c.bad("look", r#"{"path":"photo.png","view":"flat"}"#)
            .contains("works with graphs")
    );
    assert!(
        c.bad("look", r#"{"path":"river_stones","colors":3}"#)
            .contains("is a picture")
    );
    fs::remove_file(work.join("photo.png")).unwrap();
    // Several versions share one picture, and each gets its figures.
    let versions = |v: &str| format!(r#"{{"path":"river_stones","size":256,"variants":{v}}}"#);
    let answer = c.good(
        "look",
        &versions(r#"{"seed":[1,2],"size":[0.1,0.2]},"view":"flat""#),
    );
    for part in ["seed=2 size=0.1: base_color mean", "contrast fine"] {
        assert!(answer.contains(part), "{answer}");
    }
    let answer = c.good("look", &versions(r#"{"seed":[1,2]},"step":"height""#));
    assert!(answer.contains("seed=2: height, Gray"), "{answer}");
    for (wrong, reason) in [
        (r#"{"seed":[1,2,3,4],"size":[0.1,0.2,0.3]}"#, "up to 9"),
        (r#"{"seed":3}"#, "list of values"),
        (r#"{"sed":[1]}"#, "unknown parameter sed"),
    ] {
        let answer = c.bad("look", &versions(wrong));
        assert!(answer.contains(reason), "{answer}");
    }
    // Ready materials can be seen without saving them, also those built from others.
    c.good("look", r#"{"path":"dusty_tiles","size":128,"view":"flat"}"#);
    assert!(!work.join("dusty_tiles.matdesk").exists());
    // How far a tile will show when repeated, but not for the maps of a model.
    let answer = c.good("look", r#"{"path":"mossy_wall","size":128,"view":"flat"}"#);
    assert!(answer.contains("Repetition "), "{answer}");
    let answer = c.good("look", r#"{"path":"extinguisher","size":128}"#);
    assert!(!answer.contains("Repetition "), "{answer}");
    // Saving a ready material adds the files that it reads, and keeps those already there.
    let ready = r#"{"path":"props/marble.matdesk","source":"matdesk 1\nimport \"materials/mineral_veins.matdesk\"\ns = @MineralVeins()\nout height = s.veins"}"#;
    let answer = c.good("write_graph", ready);
    assert!(
        answer.contains("Added materials/mineral_veins.matdesk"),
        "{answer}"
    );
    let helper = work.join("props/materials/mineral_veins.matdesk");
    let own = fs::read_to_string(&helper).unwrap() + "# mine\n";
    fs::write(&helper, &own).unwrap();
    let again = ready.replacen('{', r#"{"replace":true,"#, 1);
    assert!(!c.good("write_graph", &again).contains("Added"));
    assert_eq!(fs::read_to_string(&helper).unwrap(), own);
    fs::remove_dir_all(work.join("props")).unwrap();
    fs::remove_file(work.join("uses.matdesk")).unwrap();
    fs::remove_dir_all(work.join("parts")).unwrap();
    fs::remove_dir_all(&copy).unwrap();

    let header = |file: &str| fs::read(work.join("exports").join(file)).unwrap()[16..26].to_vec();
    let export = r#"{"path":"set/plain.matdesk","size":64,"height":32}"#;
    let answer = c.good("export_maps", export);
    assert!(answer.contains("exports/set-plain-001"), "{answer}");
    assert_eq!(
        header("set-plain-001/normal.png"),
        [0, 0, 0, 64, 0, 0, 0, 32, 16, 2]
    );
    let first = fs::read(work.join("exports/set-plain-001/height.png")).unwrap();
    c.good(
        "export_maps",
        &export.replace("64", "16").replace(
            "\"height\":32",
            "\"map_bits\":{\"normal\":8},\"set\":{\"level\":0.1}",
        ),
    );
    assert_eq!(
        header("set-plain-002/normal.png"),
        [0, 0, 0, 16, 0, 0, 0, 16, 8, 2]
    );
    assert_eq!(
        fs::read(work.join("exports/set-plain-001/height.png")).unwrap(),
        first
    );
    let manifest = fs::read_to_string(work.join("exports/set-plain-001/material.json")).unwrap();
    assert!(manifest.contains(r#""bits":16"#));
    // A number never comes back, and an existing directory is never written into.
    fs::remove_dir_all(work.join("exports/set-plain-001")).unwrap();
    fs::create_dir(work.join("exports/set-plain-007")).unwrap();
    assert!(
        c.good("export_maps", export)
            .contains("exports/set-plain-008")
    );
    assert_eq!(
        fs::read_dir(work.join("exports/set-plain-007"))
            .unwrap()
            .count(),
        0
    );
    assert!(
        c.bad("export_maps", r#"{"path":"a.matdesk"}"#)
            .contains("not a complete material")
    );
    // Packed channels, with the masks of an unfinished graph too.
    let answer = c.good(
        "export_maps",
        r#"{"path":"set/plain.matdesk","size":16,"pack":"orm"}"#,
    );
    assert!(
        answer.contains("orm.png (8-bit)")
            && answer.contains("orm.png: R ao, G roughness, B metallic")
    );
    let answer = c.good(
        "export_maps",
        r#"{"path":"a.matdesk","size":16,"pack":{"m":["a",0.5,"ao"]}}"#,
    );
    assert!(
        answer.contains("m: ao is missing, so its channel is 1"),
        "{answer}"
    );
    assert!(
        c.bad(
            "export_maps",
            r#"{"path":"a.matdesk","size":16,"pack":"orm"}"#
        )
        .contains("none of the steps to pack")
    );
    fs::remove_dir_all(work.join("exports/set-plain-009")).unwrap();
    let answer = c.good(
        "export_maps",
        r#"{"path":"set/plain.matdesk","size":16,"target":"unreal"}"#,
    );
    for part in [
        "T_Plain_ORM.png (8-bit)",
        "DirectX (green down)",
        "every map except T_Plain_BC and preview",
    ] {
        assert!(answer.contains(part), "{answer}");
    }
    assert!(
        c.bad("export_maps", r#"{"path":"a.matdesk","target":"unity"}"#)
            .contains("a complete material")
    );
    let made = answer.split("exports/").nth(1).unwrap();
    fs::remove_dir_all(work.join("exports").join(&made[..13])).unwrap();
    fs::remove_dir_all(work.join("exports/a-001")).unwrap();
    let listed = c.good("look", "{}");
    assert!(
        listed.contains(r"a.matdesk\nexports/set-plain-002/\nexports/set-plain-007/"),
        "{listed}"
    );

    // The picture beside the render, wider than it.
    fs::copy(
        work.join("exports/set-plain-002/preview.png"),
        work.join("ref.png"),
    )
    .unwrap();
    let pair = c.good(
        "look",
        r#"{"path":"set/plain.matdesk","view":"flat","size":128,"reference":"ref.png"}"#,
    );
    assert!(pair.contains("reference on the right"));
    assert!(
        c.bad(
            "look",
            r#"{"path":"set/plain.matdesk","reference":"a.matdesk"}"#
        )
        .contains("PNG")
    );
    c.close();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nothing_outside_the_folder_is_read_or_written() {
    let dir = folder("jail");
    let work = dir.join("work");
    let secret = "graph Secret(); out height = .123";
    fs::write(dir.join("secret.matdesk"), secret).unwrap();
    fs::create_dir(dir.join("elsewhere")).unwrap();
    fs::write(work.join("ok.matdesk"), "graph Ok(); out height = .5").unwrap();
    let mut c = Client::new(&work);
    let outside = dir.join("secret.matdesk").display().to_string();
    let outside = outside.replace('\\', "/");
    for path in [
        "../secret.matdesk",
        "./../secret.matdesk",
        "sub/../../secret.matdesk",
        &outside,
        "",
        ".",
        "/",
        "..",
        ".hidden.matdesk",
        ".git/x.matdesk",
        "a/",
        "x\\\\..\\\\y.matdesk",
        "sub\\\\y.matdesk",
        "C:x.matdesk",
        "a\\u0000b.matdesk",
        "a\\nb.matdesk",
        "x.txt",
        ".matdesk",
    ] {
        for (tool, rest) in [
            ("look", ""),
            ("look", r#","view":"source""#),
            ("export_maps", r#","size":16"#),
            ("write_graph", r#","source":"a=1""#),
            ("write_graph", r#","source":"a=1","replace":true"#),
            ("write_graph", r#","edits":[{"old":"a","new":"b"}]"#),
        ] {
            let answer = c.bad(tool, &format!(r#"{{"path":"{path}"{rest}}}"#));
            assert!(!answer.contains(".123"), "{path}: {answer}");
        }
        assert!(
            !c.bad(
                "look",
                &format!(r#"{{"path":"ok.matdesk","step":"height","reference":"{path}"}}"#)
            )
            .contains("iVBOR")
        );
    }
    // Imports: present, missing and forbidden files give the same answer.
    let import = |c: &mut Client, name: &str| {
        c.bad(
            "write_graph",
            &format!(r#"{{"path":"i.matdesk","source":"graph I()\nimport \"{name}\"\nout a=1"}}"#),
        )
    };
    let present = import(&mut c, "../secret.matdesk");
    let missing = import(&mut c, "../nothing.matdesk");
    assert!(present.contains("no such graph in the folder"), "{present}");
    assert_eq!(present.replace("secret", "nothing"), missing);
    assert!(!present.contains(&dir.display().to_string()));
    c.good("write_graph", r#"{"path":"sub/i.matdesk","source":"graph I()\nimport \"../ok.matdesk\"\nout height=@Ok()"}"#);
    // A file that appears later with a forbidden import is refused as well.
    fs::write(
        work.join("late.matdesk"),
        "graph L()\nimport \"../secret.matdesk\"\nout height=@Secret()",
    )
    .unwrap();
    assert!(
        c.bad("look", r#"{"path":"late.matdesk","step":"height"}"#)
            .contains("no such graph")
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(dir.join("secret.matdesk"), work.join("link.matdesk")).unwrap();
        symlink(dir.join("elsewhere"), work.join("away")).unwrap();
        symlink(dir.join("elsewhere"), work.join("exports")).unwrap();
        symlink(dir.join("new.matdesk"), work.join("dangling.matdesk")).unwrap();
        symlink(work.join("ok.matdesk"), work.join("inner.matdesk")).unwrap();
        for call in [
            r#""path":"link.matdesk","source":"a=1","replace":true"#,
            r#""path":"dangling.matdesk","source":"a=1","replace":true"#,
            r#""path":"away/x.matdesk","source":"a=1""#,
            r#""path":"away/deep/x.matdesk","source":"a=1""#,
        ] {
            c.bad("write_graph", &format!("{{{call}}}"));
        }
        for path in ["link.matdesk", "dangling.matdesk"] {
            assert!(
                !c.bad("look", &format!(r#"{{"path":"{path}","view":"source"}}"#))
                    .contains(".123")
            );
        }
        assert!(import(&mut c, "link.matdesk").contains("no such graph"));
        c.good("look", r#"{"path":"inner.matdesk","view":"source"}"#);
        c.good(
            "write_graph",
            &format!(r#"{{"path":"plain.matdesk","source":"{PLAIN}"}}"#),
        );
        c.bad("export_maps", r#"{"path":"plain.matdesk","size":16}"#);
        assert_eq!(fs::read_dir(dir.join("elsewhere")).unwrap().count(), 0);
        assert!(!dir.join("new.matdesk").exists());
    }
    assert_eq!(
        fs::read_to_string(dir.join("secret.matdesk")).unwrap(),
        secret
    );
    c.close();
    let mut outside: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    outside.sort();
    assert_eq!(outside, ["elsewhere", "secret.matdesk", "work"]);
    let stray = fs::read_dir(&work).unwrap().filter(|e| {
        e.as_ref()
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with('.')
    });
    assert_eq!(stray.count(), 0);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_bad_folder_or_option_is_refused_at_the_start() {
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(out.stdout.is_empty());
        out.status.success()
    };
    let dir = std::env::temp_dir();
    let dir = dir.to_str().unwrap();
    assert!(run(&["--mcp", dir]));
    assert!(run(&["--mcp", dir, "--threads", "2"]));
    assert!(!run(&["--mcp", "/no/such/folder"]));
    assert!(!run(&["--mcp", dir, "--watch"]));
    assert!(!run(&["--mcp", dir, "--normal16"]));
}

/// Only where the home folder is a variable: Windows asks the system for it.
#[cfg(unix)]
#[test]
fn a_server_without_a_folder_works_at_home() {
    let home = folder("home");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .arg("--mcp")
            .env("HOME", &home)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    };
    let materials = home.join("matdesk-materials");
    assert!(run().status.success());
    assert!(materials.is_dir());
    // What is there already stays.
    fs::write(
        materials.join("mine.matdesk"),
        "graph Mine()\nout height = .5",
    )
    .unwrap();
    assert!(run().status.success());
    assert!(materials.join("mine.matdesk").is_file());
    // A file in its place is an error with its name.
    fs::remove_dir_all(&materials).unwrap();
    fs::write(&materials, "").unwrap();
    let out = run();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("matdesk-materials"));
    fs::remove_dir_all(&home).unwrap();
}

/// Two squares in space. `side` sets the UVs of the second beside the first or on it.
fn sheet(side: f64) -> String {
    let mut text = String::from("vn 0 0 1\no Panel\n");
    for (x, u) in [(0., 0.05), (1.2, 0.05 + side)] {
        for [a, b] in [[0., 0.], [1., 0.], [1., 1.], [0., 1.]] {
            text += &format!("v {} {b} 0\nvt {} {}\n", x + a, u + 0.4 * a, 0.05 + 0.4 * b);
        }
    }
    text + "usemtl Wood\nf 1/1/1 2/2/1 3/3/1 4/4/1\nusemtl Steel\nf 5/5/1 6/6/1 7/7/1 8/8/1\n"
}

#[test]
fn a_model_is_seen_dressed_and_exported_by_slot() {
    let dir = folder("model");
    let work = dir.join("work");
    fs::write(work.join("shared.obj"), sheet(0.5)).unwrap();
    fs::write(work.join("apart.obj"), sheet(0.)).unwrap();
    fs::write(
        work.join("bare.obj"),
        "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n",
    )
    .unwrap();
    let mut c = Client::new(&work);
    assert!(c.good("look", "{}").contains("shared.obj"));
    let answer = c.good("look", r#"{"path":"shared.obj","size":128}"#);
    assert!(answer.contains("Wood 50%") && answer.contains("one set of maps for the whole"));
    assert!(answer.contains(r#""type":"image""#));
    let answer = c.good("look", r#"{"path":"apart.obj","size":128,"yaw":20}"#);
    assert!(answer.contains("2 sets of maps, Wood, Steel"), "{answer}");
    let answer = c.good("look", r#"{"path":"apart.obj","size":128,"parts":"steel"}"#);
    assert!(
        answer.contains("share of the surface: Steel 100%"),
        "{answer}"
    );
    assert!(
        c.bad("look", r#"{"path":"apart.obj","parts":"Glass"}"#)
            .contains("Slots: Wood, Steel")
    );
    assert!(
        c.bad("look", r#"{"path":"bare.obj"}"#)
            .contains("no usable UVs")
    );
    assert!(
        c.bad("look", r#"{"path":"apart.obj","step":"a"}"#)
            .contains("a model takes")
    );

    let graph = |file: &str| {
        PLAIN
            .replace(r"\nh = ", &format!(r#"\nm = model(\"{file}\")\nh = "#))
            .replace("metallic = 0", r#"metallic = model_part(m,\"Steel\")"#)
            .replace("normal(h,.02)", "model_normal(h,m,.02)")
    };
    for (name, folders) in [("shared", &["."][..]), ("apart", &["Wood", "Steel"])] {
        let source = graph(&format!("{name}.obj"));
        let write = format!(r#"{{"path":"{name}.matdesk","source":"{source}"}}"#);
        let answer = c.good("write_graph", &write);
        assert!(
            answer.contains("a model with the slots Wood, Steel"),
            "{answer}"
        );
        let look = |more: &str| format!(r#"{{"path":"{name}.matdesk","size":128{more}}}"#);
        assert!(
            c.good("look", &look(""))
                .contains("The model from the front right")
        );
        c.good("look", &look(r#","yaw":10,"zoom":2"#));
        assert!(
            c.bad("look", &look(r#","view":"sphere""#))
                .contains("fit a model")
        );
        let answer = c.good("look", &look(r#","step":"metallic","slot":"Steel""#));
        assert_eq!(answer.contains("Set Steel."), name == "apart", "{answer}");
        assert!(
            c.bad("look", &look(r#","step":"metallic","slot":"Tin""#))
                .contains("no slot Tin")
        );
        let answer = c.good("export_maps", &look("").replace("128", "64"));
        assert!(answer.contains("MikkTSpace"), "{answer}");
        let made = work.join(format!("exports/{name}-001"));
        assert!(made.join("preview.png").is_file());
        assert!(made.join(format!("source/{name}.obj")).is_file());
        for folder in folders {
            assert!(made.join(folder).join("normal.png").is_file());
            let manifest = fs::read_to_string(made.join(folder).join("material.json")).unwrap();
            assert!(
                manifest.contains(r#""tangents":"mikktspace""#),
                "{manifest}"
            );
        }
    }
    c.close();
    fs::remove_dir_all(dir).unwrap();
}

/// The finished picture: small ones come back, large ones become files.
#[test]
fn a_finished_picture_is_seen_and_saved() {
    let dir = folder("final");
    let work = dir.join("work");
    fs::write(work.join("shared.obj"), sheet(0.5)).unwrap();
    let mut c = Client::new(&work);
    let write = format!(r#"{{"path":"a.matdesk","source":"{PLAIN}"}}"#);
    c.good("write_graph", &write);
    let look = |settings: &str| {
        format!(
            r#"{{"path":"a.matdesk","view":"final","size":128,"final":{{"samples":4{settings}}}}}"#
        )
    };
    let answer = c.good(
        "look",
        &look(r#","shape":"wall","yaw":30,"lamps":[{"yaw":-40,"strength":2}],"backdrop":false"#),
    );
    assert!(
        answer.contains("yaw=30") && answer.contains("lamp=yaw:-40"),
        "{answer}"
    );
    assert!(answer.contains(r#""type":"image""#));
    for (settings, said) in [
        (r#","fov":3"#, "no setting fov"),
        (r#","lamps":[{"color":3}]"#, "lamp has no color"),
        (r#","sky":"../a.hdr""#, "plain relative path"),
        (r#","maps":"exports/a-009""#, "no export"),
        (r#","target":[1,2]"#, "3 numbers"),
    ] {
        let answer = c.bad("look", &look(settings));
        assert!(answer.contains(said), "{settings}: {answer}");
    }
    let long = r#"{"path":"a.matdesk","view":"final","final":{"samples":9000}}"#;
    assert!(c.bad("look", long).contains("export_maps target=final"));
    let odd = r#"{"path":"a.matdesk","view":"final","zoom":2}"#;
    assert!(c.bad("look", odd).contains("view=final takes"));
    let odd = r#"{"path":"a.matdesk","view":"sphere","final":{}}"#;
    assert!(c.bad("look", odd).contains("view=final"));

    c.good("export_maps", r#"{"path":"a.matdesk","size":32}"#);
    let answer = c.good(
        "export_maps",
        r#"{"path":"a.matdesk","target":"final","size":96,"final":{"samples":4,"maps":"exports/a-001"}}"#,
    );
    assert!(
        answer.contains("exports/a-002/final.png") && answer.contains("96x64"),
        "{answer}"
    );
    let made = work.join("exports/a-002");
    assert!(made.join("final.png").is_file() && made.join("source.matdesk").is_file());
    let used = fs::read_to_string(made.join("final.txt")).unwrap();
    assert!(used.contains("lens=60"), "{used}");
    c.close();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn one_graph_goes_on_every_model_of_the_folder() {
    let dir = folder("models");
    let work = dir.join("work");
    fs::write(work.join("shared.obj"), sheet(0.5)).unwrap();
    fs::write(work.join("tin.obj"), sheet(0.5).replace("Steel", "Tin")).unwrap();
    fs::write(dir.join("secret.obj"), sheet(0.5)).unwrap();
    let mut c = Client::new(&work);
    let source = PLAIN
        .replace("Plain(", "Plain(m: model, ")
        .replace("metallic = 0", r#"metallic = model_part(m,\"Steel\")"#)
        .replace("normal(h,.02)", "model_normal(h,m,.02)");
    assert!(source.contains("m: model"), "{source}");
    let write = format!(r#"{{"path":"any.matdesk","source":"{source}"}}"#);
    let answer = c.good("write_graph", &write.replace("Steel", "Trim"));
    assert!(answer.contains("It works on any model"), "{answer}");
    let write = write.replace(r#""path""#, r#""replace":true,"path""#);
    c.good("write_graph", &write);
    let look = |more: &str| format!(r#"{{"path":"any.matdesk","size":128{more}}}"#);
    let answer = c.bad("look", &look(""));
    assert!(
        answer.contains("The folder has shared.obj, tin.obj"),
        "{answer}"
    );
    let answer = c.good("look", &look(r#","set":{"m":"shared.obj"}"#));
    assert!(answer.contains("front right"), "{answer}");
    let both = r#","variants":{"model":["shared.obj","tin.obj,Steel=Tin"]}"#;
    assert!(
        c.good("look", &look(both))
            .contains("model=tin.obj,Steel=Tin")
    );
    let answer = c.bad("look", &look(r#","set":{"m":"../secret.obj"}"#));
    assert!(!answer.contains("secret.obj\"}"), "{answer}");

    let export = |models: &str| format!(r#"{{"path":"any.matdesk","size":64,"models":{models}}}"#);
    let answer = c.good("export_maps", &export(r#"["tin.obj","shared.obj"]"#));
    assert!(answer.contains("1 of 2 models failed"), "{answer}");
    assert!(answer.contains("Slots: Wood, Tin"), "{answer}");
    let made = work.join("exports/any-shared-001");
    assert!(made.join("normal.png").is_file() && made.join("source/shared.obj").is_file());
    let answer = c.good(
        "export_maps",
        &export(r#"["tin.obj,Steel=Tin","shared.obj"]"#),
    );
    assert!(answer.contains("exports/any-tin-001"), "{answer}");
    assert!(work.join("exports/any-shared-002/preview.png").is_file());
    c.bad("export_maps", &export(r#"["any.matdesk"]"#));
    let shown = r#"{"path":"any.matdesk","models":["tin.obj,Steel=Tin","shared.obj"],"target":"final","size":48,"final":{"samples":2,"maps":64}}"#;
    let answer = c.good("export_maps", shown);
    assert!(answer.contains("exports/any-tin-002/final.png"), "{answer}");
    c.close();
    fs::remove_dir_all(dir).unwrap();
}

/// The server keeps results between calls. Nobody may notice from its answers.
#[test]
fn answers_are_those_of_a_fresh_server_whatever_file_changed() {
    let dir = folder("kept");
    let work = dir.join("work");
    let picture = |level: u8| {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 2, 2);
        encoder.set_color(png::ColorType::Grayscale);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[0, level, level, 40]).unwrap();
        writer.finish().unwrap();
        out
    };
    let part = |top: f32| format!("matdesk 1\ngraph Part()\nout a = noise(3,8)*{top}\n");
    let graph = |rough: f32| {
        format!(
            "matdesk 1
graph Cup()
import \"part.matdesk\"
m = model(\"cup.obj\")
p = @Part()
i = image(\"spots.png\")
steel = model_part(m,\"Steel\")
out base_color = blend(srgb(90,60,40),srgb(20,60,90),steel)
out height = p*.5+channel(i,red)*.3
out normal = model_normal(height,m,.02)
out ao = model_ao(m)
out roughness = {rough}
out metallic = steel*smoothstep(p,7,8)
"
        )
    };
    let write = |name: &str, data: &[u8]| fs::write(work.join(name), data).unwrap();
    write("cup.obj", sheet(0.).as_bytes());
    write("spots.png", &picture(200));
    write("part.matdesk", part(1.).as_bytes());
    write("cup.matdesk", graph(0.5).as_bytes());
    let looks = [
        r#"{"path":"cup.matdesk","size":192}"#,
        r#"{"path":"cup.matdesk","size":192,"yaw":70}"#,
        r#"{"path":"cup.matdesk","size":192,"step":"height","slot":"Steel"}"#,
        r#"{"path":"cup.matdesk","size":192,"step":"height"}"#,
        r#"{"path":"cup.matdesk","size":192,"view":"steps"}"#,
    ];
    let mut kept = Client::new(&work);
    let mut seen: Vec<String> = Vec::new();
    let mut round = |kept: &mut Client, changed: &str| {
        let mut fresh = Client::new(&work);
        for look in looks {
            let expected = fresh.good("look", look);
            assert_eq!(kept.good("look", look), expected, "{changed}: {look}");
            if look.contains("steps") {
                assert!(!seen.contains(&expected), "{changed} shows nothing new");
                seen.push(expected);
            }
        }
        fresh.close();
    };
    round(&mut kept, "nothing");
    write("cup.matdesk", graph(0.8).as_bytes());
    round(&mut kept, "the graph");
    write("part.matdesk", part(0.6).as_bytes());
    round(&mut kept, "an import");
    write("spots.png", &picture(120));
    round(&mut kept, "a picture");
    write("cup.obj", sheet(0.).replace("Steel", "Tin").as_bytes());
    let broken = kept.bad("look", looks[0]);
    assert!(broken.contains("Steel"), "{broken}");
    write("cup.obj", sheet(0.).replace("v 0", "v .3").as_bytes());
    round(&mut kept, "the model");
    kept.close();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_export_that_nobody_waited_for_is_not_lost() {
    let dir = folder("late");
    let work = dir.join("work");
    let mut c = Client::new(&work);
    c.good(
        "write_graph",
        &format!(r#"{{"path":"plain.matdesk","source":"{PLAIN}"}}"#),
    );
    // Long enough to give up on: the second message is read while the first call runs.
    let call = |id: u8, tool: &str, arguments: &str| {
        format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{tool}","arguments":{arguments},{META}}}}}"#
        )
    };
    c.send(&call(
        7,
        "export_maps",
        r#"{"path":"plain.matdesk","size":2048}"#,
    ));
    let made = work.join("exports/plain-001");
    let started = std::time::Instant::now();
    while !made.is_dir() {
        assert!(started.elapsed().as_secs() < 100, "no export");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    c.send(r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}}"#);
    let answer = c.ask(&call(8, "look", "{}"));
    assert!(answer.contains(r#""id":8"#), "{answer}");
    assert!(
        answer.contains("Finished after you stopped waiting") && answer.contains("plain-001"),
        "{answer}"
    );
    assert!(made.join("material.json").is_file());
    assert!(!c.good("look", "{}").contains("Finished after"));
    c.close();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_graph_from_an_editor_on_windows_can_be_edited() {
    let dir = folder("editor");
    let file = dir.join("work/note.matdesk");
    fs::write(&file, "\u{feff}n = u()\r\nm = n*2\r\nout height = m\r\n").unwrap();
    let mut c = Client::new(&dir.join("work"));
    c.good(
        "write_graph",
        r#"{"path":"note.matdesk","edits":[{"old":"n = u()\nm = n*2","new":"n = v()\nm = n*3"}]}"#,
    );
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(text, "n = v()\nm = n*3\nout height = m\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sprites_need_no_material() {
    let dir = folder("sprites");
    let work = dir.join("work");
    let mut c = Client::new(&work);
    let answer = c.good(
        "write_graph",
        r#"{"path":"p.matdesk","source":"graph Icon()\nsurface(width=2,height=1,depth=1)\nout base_color=rgb(1,.5,0)\nout opacity=shape(disc,.5)"}"#,
    );
    assert!(answer.contains("A sprite") && !answer.contains("warning"));
    let answer = c.good("look", r#"{"path":"p.matdesk","size":128}"#);
    assert!(answer.contains("on a checkerboard") && answer.contains("image/png"));
    assert!(!answer.contains("reaches the border"));
    c.good(
        "look",
        r#"{"path":"spell_circle","size":128,"zoom":2,"center":[0,0]}"#,
    );
    let answer = c.good("export_maps", r#"{"path":"p.matdesk","size":64}"#);
    assert!(answer.contains("64x32") && answer.contains("straight color"));
    assert!(!answer.contains("warning") && !answer.contains("material.json"));
    let made = work.join("exports/p-001");
    assert_eq!(&fs::read(made.join("Icon.png")).unwrap()[24..26], &[8, 6]);
    let list = r#"{"path":"p.matdesk","size":16,"premultiplied":true,"steps":["opacity"]"#;
    assert!(
        c.bad("export_maps", &format!("{list}}}"))
            .contains("sprite")
    );
    let answer = c.good("export_maps", &format!(r#"{list},"target":"sprite"}}"#));
    assert!(answer.contains("premultiplied by it") && answer.contains("opacity.png"));
    assert!(
        c.bad(
            "export_maps",
            r#"{"path":"p.matdesk","target":"sprite","pack":"orm"}"#
        )
        .contains("pack")
    );
    let guide = c.good("find_nodes", "{}");
    assert!(guide.contains("- game_panel:") && !guide.contains("{SPRITES}"));
    // Painted materials stand apart from the realistic ones, in the list and by name.
    let (real, painted) = guide.split_once("Complete **stylized** materials").unwrap();
    assert!(real.contains("- brick_wall:") && !real.contains("- stylized_"));
    assert!(painted.contains("- stylized_bricks:") && !guide.contains("{STYLIZED}"));
    let bricks = c.good("find_nodes", r#"{"query":"stylized_bricks"}"#);
    assert!(bricks.contains("a complete stylized material"));
    c.close();
    fs::remove_dir_all(dir).unwrap();
}
