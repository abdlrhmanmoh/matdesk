//! Words, SVG files, pictures and curves with handles.
use matdesk::{Field, Session};
use std::{fs, path::PathBuf};

fn session(source: &str) -> Session {
    let mut s = Session::default();
    s.apply(source).unwrap_or_else(|e| panic!("{source}: {e}"));
    s
}
fn gray(source: &str, w: u32, h: u32) -> Vec<f32> {
    let mut s = session(source);
    s.evaluate(&["a"], w, h)
        .unwrap()
        .get("a")
        .unwrap()
        .pixels()
        .to_vec()
}
fn color(s: &mut Session, w: u32, h: u32) -> Vec<[f32; 3]> {
    let run = s.evaluate(&["a"], w, h).unwrap();
    run.color("a").unwrap().pixels().to_vec()
}
fn sum(pixels: &[f32]) -> f64 {
    pixels.iter().map(|&x| f64::from(x)).sum()
}
fn fails(source: &str) -> String {
    let error = Session::default().apply(source).unwrap_err();
    error.to_string()
}

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("matdesk-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
    fn write(&self, name: &str, data: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, data).unwrap();
        path
    }
    fn load(&self, source: &str) -> Result<Session, String> {
        let path = self.write("graph.matdesk", source);
        let mut s = Session::default();
        s.load(&path).map_err(|e| e.to_string())?;
        Ok(s)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// RGBA, 8 bits.
fn png(w: u32, h: u32, at: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let mut data = Vec::new();
    let mut encoder = png::Encoder::new(&mut data, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    let pixels: Vec<u8> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .flat_map(|(x, y)| at(x, y))
        .collect();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    data
}

#[test]
fn outlines_cover_exactly_what_they_enclose() {
    let square = "<svg viewBox='0 0 8 8'><path d='M1.25 2.5H5V6.75H1.25z'/></svg>";
    let a = gray(&format!("a=svg(\"{square}\",1)"), 16, 16);
    assert!((sum(&a) / 256. - 3.75 * 4.25 / 64.).abs() < 1e-6);
    // Column 2 of row 6 is half covered, row 13 half as well.
    assert_eq!(
        [a[6 * 16 + 2], a[6 * 16 + 5], a[13 * 16 + 5]],
        [0.5, 1., 0.5]
    );
    // Fine tiles agree with the area of a disc and of a ring by either fill rule.
    let area = |markup: &str| {
        let source = format!("a=svg(\"<svg viewBox='-1 -1 2 2'>{markup}</svg>\",1)");
        4. * sum(&gray(&source, 128, 128)) / (128. * 128.)
    };
    let pi = std::f64::consts::PI;
    assert!((area("<circle r='.8'/>") - 0.64 * pi).abs() < 5e-4);
    let ring = "M.8 0A.8.8 0 0 1-.8 0 .8.8 0 0 1 .8 0zM.4 0A.4.4 0 0 1-.4 0 .4.4 0 0 1 .4 0z";
    assert!((area(&format!("<path d='{ring}'/>")) - 0.64 * pi).abs() < 5e-4);
    let odd = area(&format!("<path fill-rule='evenodd' d='{ring}'/>"));
    assert!((odd - 0.48 * pi).abs() < 5e-4);
    // The same ring as a line of width .4, and half of it as dashes.
    let line = "<circle r='.6' fill='none' stroke='red' stroke-width='.4'";
    assert!((area(&format!("{line}/>")) - 0.48 * pi).abs() < 5e-4);
    let dashes = 0.6 * pi / 8.;
    let half = area(&format!("{line} stroke-dasharray='{dashes}'/>"));
    assert!((half - 0.24 * pi).abs() < 1e-3);
}

#[test]
fn lines_have_the_corners_and_ends_that_are_asked_for() {
    let area = |style: &str, d: &str| {
        let source = format!(
            "a=svg(\"<svg viewBox='0 0 10 10'><path d='{d}' fill='none' stroke='red' stroke-width='2' style='{style}'/></svg>\",1)"
        );
        100. * sum(&gray(&source, 200, 200)) / 40000.
    };
    let near = |a: f64, b: f64| assert!((a - b).abs() < 2e-3, "{a} {b}");
    let pi = std::f64::consts::PI;
    near(area("", "M2 5H8"), 12.);
    near(area("stroke-linecap:square", "M2 5H8"), 16.);
    near(area("stroke-linecap:round", "M2 5H8"), 12. + pi);
    // Two legs of 5 that meet at a right angle share one square of 1.
    near(area("", "M2 7V2H7"), 20.);
    near(area("stroke-linejoin:bevel", "M2 7V2H7"), 19.5);
    near(area("stroke-linejoin:round", "M2 7V2H7"), 19. + pi / 4.);
    near(area("stroke-miterlimit:1", "M7 2H2V7"), 19.5);
    near(area("", "M2 2H7V7H2z"), 40.);
}

#[test]
fn everything_is_periodic() {
    for call in [
        "text(\"AB\",.4,x=X,y=Y,degrees=30)",
        "svg(\"<svg viewBox='0 0 2 1'><path d='M0 0h2v1z'/></svg>\",.8,X,Y,across=3,down=2,shift=.5)",
        "image(size=.7,x=X,y=Y,degrees=20,output=value)",
        "image(size=.5,x=X,y=Y,across=2,down=2,output=value)",
    ] {
        let at = |x: &str, y: &str| {
            let call = call.replace('X', x).replace('Y', y);
            gray(&format!("a={call}"), 64, 32)
        };
        let (a, b) = (at(".5", ".5"), at(".75", "1.25"));
        for (i, a) in a.iter().enumerate() {
            let (x, y) = (i % 64, i / 64);
            let moved = b[(y + 24) % 32 * 64 + (x + 16) % 64];
            assert!((a - moved).abs() < 1e-4, "{call} {x} {y}: {a} {moved}");
        }
    }
}

#[test]
fn words_have_the_size_that_is_asked_for() {
    let rows = |source: &str| {
        let a = gray(source, 200, 200);
        let filled = |i: &usize| a[i * 200..][..200].iter().any(|x| *x > 0.5);
        let rows: Vec<usize> = (0..200).filter(filled).collect();
        let column = |x: &usize| (0..200).any(|y| a[y * 200 + x] > 0.5);
        let columns: Vec<usize> = (0..200).filter(column).collect();
        [
            rows[0],
            rows[rows.len() - 1] + 1,
            columns[0],
            columns[columns.len() - 1] + 1,
        ]
    };
    for font in ["bold", "stencil"] {
        let [top, bottom, left, right] = rows(&format!("a=text(\"H\",.4,{font})"));
        assert_eq!([top, bottom], [60, 140], "{font}");
        assert!((left as i32 + right as i32 - 200).abs() < 3);
        // Too long words shrink to the width that is left to them.
        let [_, _, left, right] = rows(&format!("a=text(\"HHHHHHHHHHHH\",.4,{font})"));
        assert!(
            (9..13).contains(&left) && (187..192).contains(&right),
            "{left} {right}"
        );
    }
    let [_, _, left, _] = rows("a=text(\"H\",.2,align=left,x=.1)");
    assert!((20..27).contains(&left));
    let [_, _, _, right] = rows("a=text(\"H\",.2,align=right,x=.9)");
    assert!((174..181).contains(&right));
    // Half as wide on a tile that is twice as wide as high.
    let [_, _, l, r] = rows("a=text(\"H\",.4)");
    let [_, _, a, b] = rows("a=text(\"H\",.4,aspect=2)");
    assert!((r - l).abs_diff(2 * (b - a)) <= 2);
}

#[test]
fn arabic_letters_join_and_run_leftward() {
    let ink = |text: &str| sum(&gray(&format!("a=text(\"{text}\",.2,width=0)"), 256, 256));
    // Joined forms differ from single letters, which a space between them brings back.
    let single: f64 = ["س", "ل", "م"].map(ink).iter().sum();
    let apart = ink("س ل م");
    assert!((apart - single).abs() < 0.02 * single, "{apart} {single}");
    assert!((ink("سلم") - single).abs() > 0.05 * single);
    // Alef is the first letter and stands on the right.
    let a = gray("a=text(\"اب\",.3)", 100, 100);
    let tall = |x: usize| (0..100).filter(|y| a[y * 100 + x] > 0.5).count();
    let highest = (0..100).max_by_key(|&x| tall(x)).unwrap();
    assert!(highest > 55, "{highest}");
    // Lam and alef are one sign, and marks do not move the letters.
    let id = |text: &str| {
        let mut ids = gray(&format!("a=text(\"{text}\",.2,output=id)"), 256, 256);
        ids.retain(|x| *x > 0.);
        ids.sort_by(f32::total_cmp);
        ids.dedup();
        ids.len()
    };
    assert_eq!([id("لا"), id("سلام"), id("سَلَم"), id("ABC")], [1, 3, 3, 3]);
}

#[test]
fn letters_a_font_lacks_are_named() {
    let mut s = session("a=text(\"A漢B\",.2,stencil)");
    let run = s.evaluate(&["a"], 64, 64).unwrap();
    let [warning] = run.warnings() else {
        panic!("{:?}", run.warnings())
    };
    assert_eq!(warning.kind, "drawing");
    assert!(warning.message.contains('漢'));
    // The other built-in font helps out.
    let mut s = session("a=text(\"No سلام\",.2,stencil)");
    let run = s.evaluate(&["a"], 64, 64).unwrap();
    assert!(run.warnings()[0].message.contains("font bold"));
    assert!(fails("a=text(\"漢\",.2)").contains("none of these letters"));
    assert!(fails("a=text(\" \",.2)").contains("no words"));
    assert!(fails("a=text(\"A\",font=arial)").contains("bold, stencil"));
    assert!(fails("a=text(A,.2)").contains("text in quotes"));
    assert!(fails("a=text(\"A\",.2").contains("expected"));
}

#[test]
fn words_are_parameters() {
    let source = "graph Sign(words: text = \"A, \\\"B\\\"; #1)\" \"What it says\", size: number = .2)\nout a = text($words, $size)\n";
    let mut s = Session::default();
    s.apply(source).unwrap();
    let parameter = &s.parameters()[0];
    assert_eq!(parameter.default, "\"A, \\\"B\\\"; #1)\"");
    assert_eq!(parameter.description, "What it says");
    assert_eq!(parameter.accepts(), "text in quotes");
    let direct = gray("a=text(\"A, \\\"B\\\"; #1)\",.2)", 64, 64);
    assert_eq!(
        s.evaluate(&["a"], 64, 64)
            .unwrap()
            .get("a")
            .unwrap()
            .pixels()
            .to_vec(),
        direct
    );
    // From outside with or without quotes, and through a graph around it.
    for value in ["NEW\"\\nS", "\"NEW\\\"\\nS\""] {
        s.replace_inline(source, &[("words".into(), value.into())])
            .unwrap();
        let out = s
            .evaluate(&["a"], 64, 64)
            .unwrap()
            .get("a")
            .unwrap()
            .pixels()
            .to_vec();
        assert_eq!(out, gray("a=text(\"NEW\\\"\\nS\",.2)", 64, 64));
    }
    let nested = format!(
        "local {}end\ngraph Wall(name: text = \"X\")\na = @Sign(words=$name)\nb = @Sign(words=\"Y, Z\", size=.1)\nout c = b",
        &source[6..]
    );
    s.apply(&nested).unwrap();
    let run = s.evaluate(&["a", "b"], 64, 64).unwrap();
    assert_eq!(
        run.get("a").unwrap().pixels().to_vec(),
        gray("a=text(\"X\",.2)", 64, 64)
    );
    assert_eq!(
        run.get("b").unwrap().pixels().to_vec(),
        gray("a=text(\"Y, Z\",.1)", 64, 64)
    );
    for (header, message) in [
        ("words: text = HELLO", "words in quotes"),
        ("words: text", "unknown field type"),
        ("words: text = \"A\" 5", "unexpected 5"),
        ("words: text = \"A", "words in quotes"),
    ] {
        let error = fails(&format!("graph A({header})\nout a=text(\"A\")"));
        assert!(error.contains(message), "{header}: {error}");
    }
    let number = "graph A(n=1)\nout a=text($n)";
    assert!(fails(number).contains("declared as text"));
}

#[test]
fn colors_of_a_drawing_reach_past_its_edge() {
    let mut s = session(
        "a=svg(\"<svg viewBox='0 0 4 4'><path d='M0 0h4v4z' fill='#f00'/><path d='M1 1h1v1H1z' fill='#00f' opacity='.5'/></svg>\",.5,output=paint)",
    );
    let a = color(&mut s, 32, 32);
    assert_eq!(a[9 * 32 + 20], [1., 0., 0.]);
    // Half blue over nothing keeps its hue, and the edge has no black in it.
    let red_or_none = |p: &[f32; 3]| p[1] == 0. && (p[0] - 1.).abs() < 1e-5 || p[2] > 0.;
    assert!(a.iter().all(|p| *p == [0.; 3] || red_or_none(p)), "{a:?}");
    assert!(a.iter().filter(|p| p[0] > 0.).count() > 160);
    let mask = gray(
        "a=svg(\"<svg viewBox='0 0 1 1'><path d='M0 0h1v1z' opacity='.5'/></svg>\",1)",
        8,
        8,
    );
    assert_eq!(mask[7], 0.5);
}

#[test]
fn unsupported_parts_are_named_and_left_out() {
    let mut s = session(
        "a=svg(\"<svg viewBox='0 0 9 9'><text>x</text><image href='http://a/b.png'/><script>1</script><use href='other.svg#a'/><g filter='url(#f)'><path d='M0 0h5v5z L'/></g></svg>\")",
    );
    let run = s.evaluate(&["a"], 32, 32).unwrap();
    let all: Vec<_> = run.warnings().iter().map(|w| w.message.as_str()).collect();
    let all = all.join("\n");
    for part in [
        "text is left out",
        "pictures",
        "<script>",
        "other files",
        "filters",
        "stops early",
    ] {
        assert!(all.contains(part), "{part}: {all}");
    }
    for (markup, message) in [
        ("<html/>", "no SVG file"),
        ("<svg/>", "nothing in it"),
        ("<svg><text>A</text></svg>", "text is left out"),
        ("<svg><g id='a'><use href='#a'/></g></svg>", "uses itself"),
        ("<svg", "never ends"),
    ] {
        let error = fails(&format!("a=svg(\"{markup}\")"));
        assert!(error.contains(message), "{markup}: {error}");
    }
}

#[test]
fn files_come_from_the_folder_of_the_graph_only() {
    let dir = Dir::new("drawing-files");
    dir.write(
        "art/logo.svg",
        "<svg viewBox='0 0 1 1'><path d='M0 0h1v1H0z'/></svg>",
    );
    dir.write(
        "secret.svg",
        "<svg viewBox='0 0 1 1'><path d='M0 0h1v1H0z'/></svg>",
    );
    dir.write("bad.svg", "<svg><path d=5/></svg>");
    dir.write("bad.ttf", b"\0\x01\0\0junk");
    dir.write("old.otf", b"OTTO");
    dir.write("bad.png", b"\x89PNG");
    let mut s = dir.load("a = svg(\"art/logo.svg\", 1)").unwrap();
    assert_eq!(
        sum(s
            .evaluate(&["a"], 8, 8)
            .unwrap()
            .get("a")
            .unwrap()
            .pixels()
            .to_vec()
            .as_slice()),
        64.
    );
    // A patch can use what the document already names.
    s.apply("b = svg(\"art/logo.svg\", .5)").unwrap();
    for (call, message) in [
        ("svg(\"none.svg\")", "no such file"),
        ("svg(\"art\")", "expected a .svg file"),
        ("svg(\"/etc/a.svg\")", "relative to the graph"),
        ("svg(\"bad.svg\")", "broken attribute"),
        ("text(\"A\",font=\"bad.ttf\")", "not a complete TrueType"),
        ("text(\"A\",font=\"old.otf\")", "copy a TrueType (.ttf)"),
        (
            "text(\"A\",font=\"some.ttc\")",
            "expected a .ttf file; copy one",
        ),
        ("text(\"A\",font=naskh)", "copy any .ttf next to the graph"),
        ("image(\"bad.png\")", "bad.png"),
        ("image(\"art/logo.svg\")", "expected a .png file"),
    ] {
        let error = dir.load(&format!("a = {call}")).unwrap_err();
        assert!(error.contains(message), "{call}: {error}");
    }
    // Inside a folder nothing outside of it can be read, not even by a graph below.
    let art = dir.0.join("art");
    dir.write(
        "art/graph.matdesk",
        "a = svg(\"../secret.svg\")\nb = svg(\"logo.svg\")",
    );
    let error = Session::default().load_within(&art, "graph.matdesk", None, &[]);
    assert!(error.unwrap_err().to_string().contains("no such file"));
    let mut s = Session::default();
    s.load_within(&art, "graph.matdesk", Some("b = svg(\"logo.svg\")"), &[])
        .unwrap();
    assert!(fails("a = svg(\"logo.svg\")").contains("loaded from a folder"));
    // Files are watched like imports.
    let mut seen = Vec::new();
    let path = dir.write("graph.matdesk", "a = svg(\"none.svg\")");
    let _ = Session::default().load_observing(&path, &[], |p| seen.push(p.to_path_buf()));
    assert!(seen.iter().any(|p| p.ends_with("none.svg")));
}

#[test]
fn pictures_keep_their_colors_and_opacity() {
    let dir = Dir::new("drawing-pictures");
    // Left half red, right half clear green; twice as wide as high.
    let half = |x: u32, _| {
        if x < 8 {
            [255, 0, 0, 255]
        } else {
            [0, 255, 0, 0]
        }
    };
    dir.write("half.png", png(16, 8, half));
    dir.write("solid.png", png(4, 4, |x, _| [(x * 85) as u8, 128, 0, 255]));
    let mut s = dir
        .load("a = image(\"half.png\", 1, output=alpha)")
        .unwrap();
    let alpha = s
        .evaluate(&["a"], 32, 32)
        .unwrap()
        .get("a")
        .unwrap()
        .pixels()
        .to_vec();
    // Half of the width and half of the height.
    assert!((sum(&alpha) - 256.).abs() < 1e-3);
    assert_eq!(
        [alpha[16 * 32 + 2], alpha[16 * 32 + 25], alpha[2 * 32 + 2]],
        [1., 0., 0.]
    );
    let mut s = dir.load("a = image(\"half.png\", .8)").unwrap();
    let found = color(&mut s, 64, 64);
    // No green from the clear side and no black at the edges.
    assert!(
        found
            .iter()
            .all(|p| *p == [0.; 3] || (p[0] - 1.).abs() < 1e-4 && p[1] == 0.)
    );
    // Color is read as sRGB and gray as stored; both can be told otherwise.
    let one = |call: &str| {
        let mut s = dir
            .load(&format!("a = image(\"solid.png\", {call})"))
            .unwrap();
        if call.contains("value,") || call.ends_with("value") {
            f64::from(s.evaluate(&["a"], 4, 4).unwrap().get("a").unwrap().pixels()[3])
        } else {
            f64::from(color(&mut s, 4, 4)[3][1])
        }
    };
    let stored = 128. / 255.;
    assert!((one("1") - 0.21586).abs() < 1e-4);
    assert!((one("1, values=linear") - stored).abs() < 1e-6);
    assert!((one("1, output=value") - (0.2126 + 0.7152 * stored)).abs() < 1e-5);
    // It fills the tile exactly, and copies that touch go on into each other.
    let mut s = dir
        .load("a = image(\"solid.png\", 1, output=alpha)")
        .unwrap();
    let run = s.evaluate(&["a"], 9, 9).unwrap();
    assert!(run.get("a").unwrap().pixels().iter().all(|x| *x == 1.));
    assert!(
        run.warnings()
            .iter()
            .any(|w| w.message.contains("no transparent parts"))
    );
    let mut s = dir.load("a = image(\"solid.png\", .5, across=2, down=2, x=.25, y=.25, resample=nearest, values=linear)").unwrap();
    let blocks = color(&mut s, 8, 8);
    let reds: Vec<_> = blocks[..8].iter().map(|p| (p[0] * 3.).round()).collect();
    assert_eq!(reds, [0., 1., 2., 3., 0., 1., 2., 3.]);
}

#[test]
fn reduced_pictures_keep_their_average() {
    let dir = Dir::new("drawing-average");
    let noise = |x: u32, y: u32| [(x * 97 + y * 57) as u8, 0, 0, 255];
    dir.write("noise.png", png(256, 256, noise));
    let mean = |size: u32| {
        let mut s = dir.load("a = image(\"noise.png\", output=value)").unwrap();
        let field: Vec<f32> = s
            .evaluate(&["a"], size, size)
            .unwrap()
            .get("a")
            .unwrap()
            .pixels()
            .to_vec();
        sum(&field) / f64::from(size * size)
    };
    let full = mean(256);
    for size in [128, 50, 16] {
        assert!((mean(size) - full).abs() < 1e-3, "{size}");
    }
}

#[test]
fn curves_with_handles_are_paths() {
    let area = |source: &str| sum(&gray(source, 128, 128)) / (128. * 128.);
    let square = area("a=fill(bezier(\"M.25 .25H.75V.5h-.5z\"))");
    assert!((square - 0.125).abs() < 1e-6);
    // Outside the tile goes on at the other side.
    let across = area("a=fill(bezier(\"M.75 .875h.5v.25h-.5z\"))");
    assert!((across - 0.125).abs() < 1e-6);
    let line = gray("a=bezier(\"M.1 .5L.9 .5\")|>stroke(.1)", 64, 64);
    let old = gray("a=path(0,0,.1,.5,.9,.5)|>stroke(.1)", 64, 64);
    assert_eq!(line, old);
    // One curve of a file lies on the drawing.
    let file = "<svg viewBox='0 0 4 2'><rect width='1' height='1'/><path d='M1 0C2 0 3 1 3 2' fill='none' stroke='red' stroke-width='.08'/></svg>";
    let drawn = gray(
        &format!("a=svg(\"{file}\",.8,degrees=20,output=id)"),
        64,
        64,
    );
    let line = gray(
        &format!("a=svg_path(\"{file}\",2,.8,degrees=20)|>stroke(.001)"),
        64,
        64,
    );
    for (id, away) in drawn.iter().zip(&line) {
        assert!(*id != 1. || *away < 0.012, "{away}");
    }
    for (source, message) in [
        ("a=bezier(\"M0 0L1 1M2 2L3 3\")|>stroke(.1)", "there are 2"),
        ("a=bezier(\"\")|>stroke(.1)", "there are 0"),
        ("a=bezier(\"M0 0L9 9\")|>stroke(.1)", "leaves -1..2"),
        ("a=fill(gradient())", "expects a path"),
    ] {
        assert!(
            fails(source).contains(message),
            "{source}: {}",
            fails(source)
        );
    }
    let far = fails(&format!("a=svg_path(\"{file}\",3)|>stroke(.1)"));
    assert!(far.contains("has 2 curves"));
}

/// Files come from anywhere: whatever they hold must end in a picture or an error.
#[test]
fn damaged_files_never_panic() {
    let dir = Dir::new("drawing-damage");
    let mut state = 7_u64;
    let mut random = |n: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 33) as usize % n
    };
    let font = include_bytes!("../fonts/cairo-bold.ttf");
    let picture = png(9, 7, |x, y| [x as u8 * 20, y as u8 * 30, 9, x as u8 * 25]);
    let markup = b"<svg viewBox='0 0 9 9'><style>.a{fill:red;stroke:#123 }</style><g transform='rotate(9 1 2) scale(2)'><path class='a' d='M1 1a2 3 4 0 1 5 6q1 2 3 4t5 6c1 2 3 4 5 6s1 2 3 4z' stroke-dasharray='1 2'/><rect width='3' height='4' rx='1'/><polygon points='1,2 3,4 5,1'/></g></svg>";
    for round in 0..300 {
        for (name, data, call) in [
            (
                "a.ttf",
                font.as_slice(),
                "text(\"سلام AV fi\",font=\"a.ttf\")",
            ),
            ("a.png", &picture, "image(\"a.png\",output=value)"),
            ("a.svg", markup, "svg(\"a.svg\")"),
        ] {
            let mut data = data.to_vec();
            for _ in 0..=random(4) {
                // Mostly the tables at the front, where the offsets are.
                let n = if random(2) == 0 {
                    data.len().min(400)
                } else {
                    data.len()
                };
                data[random(n)] = random(256) as u8;
            }
            if round % 5 == 0 {
                data.truncate(random(data.len()));
            }
            dir.write(name, &data);
            if let Ok(mut s) = dir.load(&format!("a = {call}")) {
                let _ = s.evaluate(&["a"], 16, 16).map(drop);
            }
        }
    }
}

#[test]
fn fields_are_finite_and_within_bounds() {
    for call in [
        "text(\"gjpq\\n%&@\",.3,spacing=.3,leading=.7)",
        "text(\"سَلامٌ\",.5,width=0,output=id)",
        "image(size=.3,across=5,down=4,shift=.3,degrees=77,output=alpha)",
    ] {
        for (w, h) in [(1, 1), (7, 31), (65, 64)] {
            let field = Field::new(w, h, gray(&format!("a={call}"), w, h)).unwrap();
            assert!(
                field.pixels().iter().all(|x| (0. ..=1.).contains(x)),
                "{call}"
            );
        }
    }
}
