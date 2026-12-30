use matdesk::{EngineConfig, ErrorReport, Run, Session, linear_to_srgb, shade};
use png::{BitDepth, ColorType};
use std::{
    env, fs,
    io::{self, BufWriter, Read, Write},
    path::Path,
    process::ExitCode,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

mod raster_cli;
use raster_cli::Binding;

mod iteration;
use iteration::Workspace;
const HELP: &str = "Usage: matdesk [OPTIONS] COMMAND
  --nodes [FILTER]                 List operations and graphs
  --inspect NAME                   Show a signature and example
  FILE --interface                 Show graph inputs and outputs
  FILE [--data] NODE WIDTH HEIGHT OUTPUT.png
  FILE --pbr WIDTH HEIGHT DIR
  FILE --view VIEW WIDTH [HEIGHT] OUTPUT.png [YAW PITCH ZOOM]
    VIEW: sphere, cube, plane, tiled or quad; omit camera for quad

Options:
  --set NAME=VALUE                 Override a root parameter (repeatable)
  --bitmap NAME MODE FILTER PNG    Bind gray, linear or srgb input
  --compare REFERENCE.png          Labeled pair for a node or view
  --crop X Y WIDTH HEIGHT          Compare matching windows
  --watch                          Re-render one PNG on dependency changes
  --threads N                      Worker count (1..256)
  --error-format text|json         Diagnostic format
Use - for stdin; -- ends option parsing.";

const MAX_CLI_THREADS: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ErrorFormat {
    Text,
    Json,
}

struct Options {
    sets: Vec<(String, String)>,
    watch: bool,
    compare: Option<String>,
    crop: Option<[u32; 4]>,
    bitmaps: Vec<Binding>,
    threads: Option<usize>,
    error_format: ErrorFormat,
}

fn parse_threads(value: &str) -> std::result::Result<usize, String> {
    let count: usize = value
        .parse()
        .map_err(|_| format!("invalid thread count {value:?}; expected 1..={MAX_CLI_THREADS}"))?;
    if !(1..=MAX_CLI_THREADS).contains(&count) {
        return Err(format!(
            "invalid thread count {value:?}; expected 1..={MAX_CLI_THREADS}"
        ));
    }
    Ok(count)
}

fn set_error(slot: &mut Option<String>, message: String) {
    if slot.is_none() {
        *slot = Some(message);
    }
}

/// Strip global options from anywhere in the argument list. Options need not
/// appear before the command; `--` ends option parsing.
fn parse_options(raw: Vec<String>) -> (Options, Vec<String>, Option<String>) {
    let mut options = Options {
        sets: vec![],
        watch: false,
        compare: None,
        crop: None,
        bitmaps: Vec::new(),
        threads: None,
        error_format: ErrorFormat::Text,
    };
    let mut args = Vec::with_capacity(raw.len());
    let mut error = None;
    let mut i = 0;
    while i < raw.len() {
        let arg = raw[i].as_str();
        if arg == "--" {
            args.extend(raw.iter().skip(i + 1).cloned());
            break;
        }
        if arg == "--watch" {
            options.watch = true
        } else if arg == "--crop" {
            let [x, y, w, h, ..] = &raw[i + 1..] else {
                set_error(&mut error, "--crop expects X Y WIDTH HEIGHT".into());
                break;
            };
            match [x, y, w, h].map(|n| n.parse()) {
                [Ok(x), Ok(y), Ok(w), Ok(h)] => options.crop = Some([x, y, w, h]),
                _ => set_error(&mut error, "invalid crop".into()),
            }
            i += 4;
        } else if matches!(arg, "--set" | "--compare") {
            let Some(value) = raw.get(i + 1) else {
                set_error(&mut error, format!("{arg} requires a value"));
                break;
            };
            i += 1;
            if arg == "--compare" {
                options.compare = Some(value.clone())
            } else if let Some((name, value)) = value.split_once('=') {
                options.sets.push((name.into(), value.into()))
            } else {
                set_error(&mut error, "--set expects NAME=VALUE".into())
            }
        } else if arg == "--bitmap" {
            let [name, mode, filter, path, ..] = &raw[i + 1..] else {
                set_error(&mut error, "--bitmap expects NAME MODE FILTER FILE".into());
                break;
            };
            if options.bitmaps.iter().any(|b| b.name == *name) {
                set_error(&mut error, format!("duplicate bitmap {name}"));
            }
            options.bitmaps.push(Binding {
                name: name.clone(),
                mode: mode.clone(),
                filter: filter.clone(),
                path: path.clone(),
            });
            i += 4;
        } else if let Some(value) = arg.strip_prefix("--threads=") {
            match parse_threads(value) {
                Ok(threads) => options.threads = Some(threads),
                Err(message) => set_error(&mut error, message),
            }
        } else if arg == "--threads" {
            match raw.get(i + 1) {
                Some(value) => {
                    i += 1;
                    match parse_threads(value) {
                        Ok(threads) => options.threads = Some(threads),
                        Err(message) => set_error(&mut error, message),
                    }
                }
                None => {
                    set_error(&mut error, "--threads requires a value".into());
                    break;
                }
            }
        } else if let Some(value) = arg.strip_prefix("--error-format=") {
            match value {
                "text" => options.error_format = ErrorFormat::Text,
                "json" => options.error_format = ErrorFormat::Json,
                other => set_error(
                    &mut error,
                    format!("invalid error format {other:?}; expected text or json"),
                ),
            }
        } else if arg == "--error-format" {
            match raw.get(i + 1).map(String::as_str) {
                Some("text") => {
                    options.error_format = ErrorFormat::Text;
                    i += 1;
                }
                Some("json") => {
                    options.error_format = ErrorFormat::Json;
                    i += 1;
                }
                Some(other) => {
                    i += 1;
                    set_error(
                        &mut error,
                        format!("invalid error format {other:?}; expected text or json"),
                    );
                }
                None => {
                    set_error(&mut error, "--error-format requires a value".into());
                    break;
                }
            }
        } else {
            args.push(raw[i].clone());
        }
        i += 1;
    }
    (options, args, error)
}
fn byte(x: f32) -> u8 {
    (x.clamp(0., 1.) * 255.).round() as u8
}
fn png(
    path: &Path,
    [w, h]: [u32; 2],
    color: ColorType,
    depth: BitDepth,
    pixels: Vec<u8>,
) -> Result<()> {
    let mut out = BufWriter::new(fs::File::create(path)?);
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(color);
    encoder.set_depth(depth);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    out.flush()?;
    Ok(())
}
fn map(run: &Run, name: &str, path: &Path) -> Result<()> {
    let preview = run.region(name).map(|r| r.preview());
    if let Some(f) = run.get(name).or(preview.as_ref()) {
        png(
            path,
            f.dimensions(),
            ColorType::Grayscale,
            BitDepth::Eight,
            f.pixels().iter().copied().map(byte).collect(),
        )
    } else if let Some(f) = run.color(name) {
        png(
            path,
            f.dimensions(),
            ColorType::Rgb,
            BitDepth::Eight,
            f.pixels()
                .iter()
                .flat_map(|p| p.map(|x| byte(linear_to_srgb(x))))
                .collect(),
        )
    } else {
        let f = run
            .normal(name)
            .ok_or("expected a gray, color, normal or region field; render a path through stroke or a layout through splatter")?;
        png(
            path,
            f.dimensions(),
            ColorType::Rgb,
            BitDepth::Eight,
            f.pixels()
                .iter()
                .flat_map(|p| p.map(|x| byte(0.5 + 0.5 * x)))
                .collect(),
        )
    }
}
use matdesk::inspect::{Camera, MAPS, Material, View};
fn inspect(file: &str, args: &[String], opts: &Options, workspace: &mut Workspace) -> Result<()> {
    let [name, width, rest @ ..] = args else {
        return Err("expected VIEW WIDTH [HEIGHT] OUTPUT.png".into());
    };
    let (height, path, options) = match rest {
        [height, path, tail @ ..] if tail.is_empty() || tail.len() == 3 => (height, path, tail),
        [path, tail @ ..] => (width, path, tail),
        _ => return Err("expected output path".into()),
    };
    let view = match name.as_str() {
        "sphere" => View::Sphere,
        "cube" => View::Cube,
        "plane" => View::Plane,
        "tiled" => View::Tiled,
        "quad" => View::Quad,
        _ => return Err("expected sphere|cube|plane|tiled|quad".into()),
    };
    let camera = match options {
        [] => view.camera(),
        [yaw, pitch, zoom] if view != View::Quad => Camera {
            yaw: yaw.parse()?,
            pitch: pitch.parse()?,
            zoom: zoom.parse()?,
        },
        _ => return Err("expected YAW PITCH ZOOM for single views only".into()),
    };
    let dims = [width.parse::<u32>()?, height.parse::<u32>()?];
    if !dims.iter().all(|n| (1..=4096).contains(n)) {
        return Err("panel dimensions must be 1..=4096".into());
    }
    let session = load(file, opts, workspace, Some(path))?;
    let run = session.evaluate_outputs(&MAPS, dims[0], dims[1])?;
    let mat = Material::new(&run)?;
    let start = std::time::Instant::now();
    let pixels = mat.render_rect(view, dims, camera)?;
    let elapsed = start.elapsed();
    let [w, h] = dims.map(|n| if view == View::Quad { 2 * n } else { n });
    iteration::publish(path, opts, |p| {
        png(p, [w, h], ColorType::Rgb, BitDepth::Eight, pixels)
    })?;
    println!("{name} {w}x{h} -> {path} (render {elapsed:.2?})");
    Ok(())
}
fn export(run: &Run, dir: &Path) -> Result<()> {
    let base = run.color("base_color").ok_or("expected RGB base_color")?;
    let normal = run.normal("normal").ok_or("expected tangent normal")?;
    let scalar = |name: &str| {
        run.get(name)
            .map(|f| f.pixels())
            .ok_or_else(|| format!("expected scalar {name}"))
    };
    let (ao, r, m, h) = (
        scalar("ao")?,
        scalar("roughness")?,
        scalar("metallic")?,
        scalar("height")?,
    );
    fs::create_dir_all(dir)?;
    for name in &MAPS[..5] {
        map(run, name, &dir.join(format!("{name}.png")))?;
    }
    png(
        &dir.join("height.png"),
        base.dimensions(),
        ColorType::Grayscale,
        BitDepth::Sixteen,
        h.iter()
            .flat_map(|x| ((x.clamp(0., 1.) * 65535.).round() as u16).to_be_bytes())
            .collect(),
    )?;
    let preview = base
        .pixels()
        .iter()
        .enumerate()
        .flat_map(|(i, &c)| {
            shade(c, normal.pixels()[i], ao[i], r[i], m[i]).map(|x| byte(linear_to_srgb(x)))
        })
        .collect();
    png(
        &dir.join("preview.png"),
        base.dimensions(),
        ColorType::Rgb,
        BitDepth::Eight,
        preview,
    )
}
fn render(args: &[String], opts: &Options, workspace: &mut Workspace) -> Result<()> {
    if args == ["--help"] || args == ["-h"] {
        println!("{HELP}");
        return Ok(());
    }
    if opts.crop.is_some() && opts.compare.is_none() {
        return Err("--crop requires --compare".into());
    }
    let discovery = args
        .first()
        .is_some_and(|s| matches!(s.as_str(), "--nodes" | "--inspect"));
    let interface = args.get(1).is_some_and(|s| s == "--interface");
    if discovery && !opts.sets.is_empty() {
        return Err("--set requires a graph".into());
    }
    if (discovery || interface) && (opts.watch || opts.compare.is_some()) {
        return Err("expected a PNG render".into());
    }

    if args.first().map(String::as_str) == Some("--nodes") {
        if args.len() > 2 {
            return Err("usage: matdesk --nodes [FILTER]".into());
        }
        for info in matdesk::discovery::nodes(args.get(1).map_or("", String::as_str)) {
            println!("{} [{}]", info.signature(false), info.category);
        }
        return Ok(());
    }
    if args.first().map(String::as_str) == Some("--inspect") {
        let [_, name] = args else {
            return Err("usage: matdesk --inspect NAME".into());
        };
        let entry = matdesk::discovery::inspect(name)
            .ok_or_else(|| format!("unknown node {name}; try --nodes"))?;
        print!("{}", entry.documentation());
        return Ok(());
    }
    if let [file, flag] = args
        && flag == "--interface"
    {
        println!("{}", load(file, opts, workspace, None)?.interface());
        return Ok(());
    }
    if let [file, flag, rest @ ..] = args
        && flag == "--view"
    {
        return inspect(file, rest, opts, workspace);
    }
    let (file, target, width, height, path, linear) = match args {
        [file, flag, target, width, height, path] if flag == "--data" => {
            (file, target, width, height, path, true)
        }
        [file, target, width, height, path] => (file, target, width, height, path, false),
        _ => {
            return Err("usage: matdesk --help".into());
        }
    };
    let (w, h) = (width.parse::<u32>()?, height.parse::<u32>()?);
    if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
        return Err("dimensions must be 1..=8192".into());
    }
    if target == "--pbr" && (opts.watch || opts.compare.is_some()) {
        return Err("--pbr requires a one-shot export".into());
    }
    if linear && opts.compare.is_some() {
        return Err("--compare expects display output".into());
    }
    let session = load(file, opts, workspace, Some(path))?;
    if target == "--pbr" {
        export(&session.evaluate_outputs(&MAPS, w, h)?, Path::new(path))?
    } else {
        let run = session.evaluate_outputs(&[target], w, h)?;
        iteration::publish(path, opts, |p| {
            if linear {
                raster_cli::data(&run, target, p)
            } else {
                map(&run, target, p)
            }
        })?
    }
    println!("{target} {w}x{h} -> {path}");
    Ok(())
}
fn load<'a>(
    file: &str,
    opts: &Options,
    workspace: &'a mut Workspace,
    output: Option<&str>,
) -> Result<&'a mut Session> {
    let session = &mut workspace.session;
    if file == "-" {
        let mut s = String::new();
        io::stdin().read_to_string(&mut s)?;
        if opts.sets.is_empty() {
            session.apply(&s)?
        } else {
            session.replace_inline(&s, &opts.sets)?
        }
    } else if opts.watch {
        let files = &mut workspace.files;
        files.clear();
        for bitmap in &opts.bitmaps {
            files.track(Path::new(&bitmap.path));
        }
        if let Some(reference) = &opts.compare {
            files.track(Path::new(reference));
        }
        session.load_observing(file, &opts.sets, |path| files.track(path))?;
        if let Some(path) = output
            && files.contains(Path::new(path))
        {
            return Err("watch output cannot overwrite an input".into());
        }
    } else {
        session.load_with_parameters(file, &opts.sets)?;
    }
    for binding in &opts.bitmaps {
        binding.bind(session)?
    }
    Ok(session)
}
fn diagnostic(error: Box<dyn std::error::Error>, format: ErrorFormat) {
    let report = error
        .downcast_ref::<matdesk::Error>()
        .map(matdesk::Error::report)
        .unwrap_or_else(|| ErrorReport::simple("cli", error.to_string()));
    match format {
        ErrorFormat::Text => eprintln!("matdesk: {}", report.text),
        ErrorFormat::Json => eprintln!("{}", report.to_json()),
    }
}
fn main() -> ExitCode {
    let raw: Vec<_> = env::args().skip(1).collect();
    let (options, args, parse_error) = parse_options(raw);
    let result = match parse_error {
        Some(message) => Err(message.into()),
        None => {
            let run = || iteration::execute(&args, &options);
            match options.threads {
                Some(threads) => EngineConfig::new(threads).run(run),
                None => run(),
            }
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            diagnostic(error, options.error_format);
            ExitCode::FAILURE
        }
    }
}
