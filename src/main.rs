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

const MAX_CLI_THREADS: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ErrorFormat {
    Text,
    Json,
}

struct Options {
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
        if arg == "--bitmap" {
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
fn inspect(file: &str, args: &[String], bitmaps: &[Binding]) -> Result<()> {
    let [name, size, path, options @ ..] = args else {
        return Err("expected VIEW SIZE OUTPUT.png [YAW PITCH ZOOM]".into());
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
    let size = size.parse::<u32>()?;
    if !(1..=4096).contains(&size) {
        return Err("panel size must be 1..=4096".into());
    }
    let session = load(file, bitmaps)?;
    let run = session.graph().evaluate_outputs(&MAPS, size, size)?;
    let mat = Material::new(&run)?;
    let start = std::time::Instant::now();
    let pixels = mat.render(view, size, camera)?;
    let elapsed = start.elapsed();
    let side = if view == View::Quad { 2 * size } else { size };
    png(
        Path::new(path),
        [side, side],
        ColorType::Rgb,
        BitDepth::Eight,
        pixels,
    )?;
    println!("{name} {side}x{side} -> {path} (render {elapsed:.2?})");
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
fn render(args: &[String], bitmaps: &[Binding]) -> Result<()> {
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
        println!("{}", load(file, bitmaps)?.interface());
        return Ok(());
    }
    if let [file, flag, rest @ ..] = args
        && flag == "--view"
    {
        return inspect(file, rest, bitmaps);
    }
    let (file, target, width, height, path, linear) = match args {
        [file, flag, target, width, height, path] if flag == "--data" => {
            (file, target, width, height, path, true)
        }
        [file, target, width, height, path] => (file, target, width, height, path, false),
        _ => {
            return Err("usage: matdesk [--threads N] [--error-format text|json] --nodes [FILTER] | matdesk --inspect NAME | matdesk FILE|- --interface | matdesk [--bitmap NAME MODE FILTER PNG] FILE|- [--data] NODE WIDTH HEIGHT OUTPUT.png | matdesk FILE|- --pbr WIDTH HEIGHT DIR | matdesk FILE|- --view VIEW SIZE OUTPUT.png [YAW PITCH ZOOM]".into());
        }
    };
    let (w, h) = (width.parse::<u32>()?, height.parse::<u32>()?);
    if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
        return Err("dimensions must be 1..=8192".into());
    }
    let session = load(file, bitmaps)?;
    if linear {
        raster_cli::data(
            &session.graph().evaluate_outputs(&[target], w, h)?,
            target,
            Path::new(path),
        )?
    } else if target == "--pbr" {
        export(
            &session.graph().evaluate_outputs(&MAPS, w, h)?,
            Path::new(path),
        )?
    } else {
        map(
            &session.graph().evaluate_outputs(&[target], w, h)?,
            target,
            Path::new(path),
        )?
    }
    println!("{target} {w}x{h} -> {path}");
    Ok(())
}
fn load(file: &str, bitmaps: &[Binding]) -> Result<Session> {
    let mut session = Session::default();
    if file == "-" {
        let mut s = String::new();
        io::stdin().read_to_string(&mut s)?;
        session.apply(&s)?;
    } else {
        session.load(file)?;
    }
    for binding in bitmaps {
        binding.bind(&mut session)?;
    }
    Ok(session)
}
fn main() -> ExitCode {
    let raw: Vec<_> = env::args().skip(1).collect();
    let (options, args, parse_error) = parse_options(raw);
    let result = match parse_error {
        Some(message) => Err(message.into()),
        None => {
            let run = || render(&args, &options.bitmaps);
            match options.threads {
                Some(threads) => EngineConfig::new(threads).run(run),
                None => run(),
            }
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let report = error
                .downcast_ref::<matdesk::Error>()
                .map(matdesk::Error::report)
                .unwrap_or_else(|| ErrorReport::simple("cli", error.to_string()));
            match options.error_format {
                ErrorFormat::Text => eprintln!("matdesk: {}", report.text),
                ErrorFormat::Json => eprintln!("{}", report.to_json()),
            }
            ExitCode::FAILURE
        }
    }
}
