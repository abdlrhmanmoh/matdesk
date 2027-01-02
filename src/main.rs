use matdesk::{
    Depth, EngineConfig, ErrorReport, Light, Lighting, Model, Run, Session, Shot,
    export::{self, Depths, Format, Image},
};
use png::{BitDepth, ColorType};
use std::{
    collections::BTreeSet,
    env, fs,
    io::{self, BufWriter, Read, Write},
    path::Path,
    process::ExitCode,
    sync::{Arc, Mutex},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

mod raster_cli;
use raster_cli::Binding;

mod batch_cli;
mod choices;
mod final_cli;
mod iteration;
use iteration::Workspace;

mod mcp;
const HELP: &str = "Usage: matdesk [OPTIONS] COMMAND
  --nodes [FILTER]                 List operations and graphs
  --inspect NAME [--json]          Show a signature and example
  FILE --interface [--json]        Show graph inputs, parameters and outputs
  FILE [--data] NODE WIDTH HEIGHT OUTPUT.png
  FILE --pbr WIDTH HEIGHT DIR
  FILE --sprite WIDTH HEIGHT OUTPUT.png  base_color with opacity as alpha, one picture
  PHOTO --palette [COUNT]          Main colors of a PNG or JPEG with their shares
  FILE --steps SIZE [OUTPUT.png] [--json]  Show and check every step
  FILE --view VIEW WIDTH [HEIGHT] OUTPUT.png [YAW PITCH ZOOM]
    VIEW: sphere, cube, plane, tiled or quad; omit camera for quad.
    sprite is that picture on a checkerboard, on black and on white
    flat is the lit tile straight on, without camera; from WIDTH alone it keeps the
    proportions of surface(width=,height=)
    model shows a graph made for a model on it, from four sides or from one camera
  FILE --final WIDTH HEIGHT OUTPUT.png [SETTING=VALUE...]
    The finished picture: light that bounces, a lens and lamps. Slower than --view. A model
    in its maps, or a tile on a ball. Common settings, in any order:
      yaw=35 pitch=20 lens=60 zoom=1 frame=Body,Lid fstop=4 samples=128 exposure=0
      lamp=yaw:-50,pitch:45,strength:2,kelvin:5600 (repeatable) sky=studio backdrop=off
      shape=ground maps=2048, or maps=FOLDER of --pbr to spare making them again
    --final help lists them all
  FILE --batch DIR ITEM...         Several pictures and exports in one run: sphere=512
                                   flat=1024 tiled=512 pbr=1024 pbr=2048 final=1024x768
                                   Each shares the work of the others and is the same as on
                                   its own. NAME:KIND=SIZE names it, as side:plane=640x360;
                                   settings go in quotes: 'low:final=1024 pitch=5 samples=64'
                                   or 'near:sphere=512 yaw=30 pitch=10 zoom=2'. batch.json
                                   lists what was made
  FILE --seams SIZE [--json]       How every map meets itself at the border, next to how much
                                   it changes inside, and whether anything is really cut
  MODEL.glb --model [OUTPUT.png]   What a model holds: size, slots, objects, UV problems
  --mcp [FOLDER]                   Serve agents over stdio, inside one folder; without a name
                                   it is matdesk-materials in your home folder, made if missing
  --version                        Show the version

Options:
  --set NAME=VALUE                 Override a root parameter (repeatable)
  --on MODEL...                    Run the graph on other models with UVs, one or many: --pbr
                                   makes a folder for each, --view model one picture of all.
                                   MODEL.glb,Metal=Steel+Bolts,Rope= says which of its slots
                                   or objects the graph means; --set model=MODEL.glb is for one
  --bitmap NAME MODE FILTER PNG    Bind gray, linear or srgb input
  --compare REFERENCE.png          Labeled pair for a node or view
  --crop X Y WIDTH HEIGHT          Compare matching windows
  --bits 8|16                      Bit depth of saved files; NAME=16 for one map
  --normal16                       Same as --bits normal=16
  --target ENGINE                  With --pbr: the files and names of blender (default),
                                   gltf, godot, unreal, unity or specgloss
  --normals opengl|directx         Green of the normal map up or down
  --gloss                          Glossiness in place of roughness
  --pack orm                       Also save ao, roughness and metallic as red, green and
                                   blue of one file; NAME=A,B,C[,D] for others
  --premultiplied                  With --sprite: color already multiplied by alpha
  --displace N                     Relief in 3D views: 1 is the real depth, 0 none, up to 20
  --detail N                       Precision of that relief: 1 is quick, up to 4
  --light front|behind|even|chart  Behind shows glass against a bright sky, as in a window;
                                   even is a gray dome, to compare colors and roughness;
                                   chart puts things near and far behind glass
  --exposure STOPS                 Views brighter or darker: 1 is twice, -1 half the light
  --watch                          Re-render one PNG on dependency changes
  --threads N                      Worker count (1..256)
  --timings                        Say on stderr which steps took the time
  --error-format text|json         Diagnostic format
Use - for stdin; -- ends option parsing.";

const MAX_CLI_THREADS: usize = 256;
const DATA_KIND: &str =
    "--data expects Color; use rgb_channels to pack or normal_encode for normals";

#[derive(Clone, Copy, PartialEq, Eq)]
enum ErrorFormat {
    Text,
    Json,
}

#[derive(Clone)]
struct Options {
    sets: Vec<(String, String)>,
    /// Models to run the graph on, one after the other.
    on: Vec<String>,
    watch: bool,
    compare: Option<String>,
    crop: Option<[u32; 4]>,
    bitmaps: Vec<Binding>,
    threads: Option<usize>,
    timings: bool,
    error_format: ErrorFormat,
    normal16: bool,
    depths: Depths,
    request: export::Request,
    premultiplied: bool,
    /// Displacement and detail of 3D views.
    displace: Option<f64>,
    detail: Option<f64>,
    light: Light,
    /// In stops, for views.
    exposure: f64,
    /// Warnings that were given already, where one run makes several pictures.
    said: Option<Arc<Mutex<BTreeSet<String>>>>,
}
impl Options {
    fn lighting(&self) -> Lighting {
        Lighting::new(self.light, self.exposure)
    }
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
        on: vec![],
        watch: false,
        compare: None,
        crop: None,
        bitmaps: Vec::new(),
        threads: None,
        timings: false,
        error_format: ErrorFormat::Text,
        normal16: false,
        depths: Depths::default(),
        request: export::Request::default(),
        premultiplied: false,
        displace: None,
        detail: None,
        light: Light::Front,
        exposure: 0.,
        said: None,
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
        } else if arg == "--on" {
            let given = raw[i + 1..].iter();
            let given = given.take_while(|a| !a.starts_with("--") && matdesk::chooses_model(a));
            let before = options.on.len();
            options.on.extend(given.cloned());
            if options.on.len() == before {
                let message = "--on expects models, such as drum.glb or models/*.glb";
                set_error(&mut error, message.into());
            }
            i += options.on.len() - before;
        } else if arg == "--normal16" {
            options.normal16 = true
        } else if arg == "--timings" {
            options.timings = true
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
        } else if arg == "--premultiplied" {
            options.premultiplied = true
        } else if arg == "--gloss" {
            options.request.glossiness = true
        } else if ["--pack", "--target", "--normals"].contains(&arg) {
            i += 1;
            let request = &mut options.request;
            let value = raw.get(i).map_or("", String::as_str);
            let done = match arg {
                "--pack" => export::Pack::parse(value).map(|pack| request.packs.push(pack)),
                "--target" => match export::Target::parse(value) {
                    Some(target) => {
                        request.target = target;
                        Ok(())
                    }
                    None => Err(format!("one of {}", export::Target::NAMES.join(", "))),
                },
                _ => match value {
                    "opengl" | "directx" => {
                        request.normals_down = Some(value == "directx");
                        Ok(())
                    }
                    _ => Err("opengl or directx".into()),
                },
            };
            if let Err(message) = done {
                set_error(&mut error, format!("{arg} {value}: {message}"));
            }
        } else if arg == "--bits" {
            let Some(value) = raw.get(i + 1) else {
                set_error(&mut error, "--bits requires a value".into());
                break;
            };
            i += 1;
            let (name, bits) = match value.split_once('=') {
                Some((name, bits)) => (Some(name), bits),
                None => (None, value.as_str()),
            };
            let depths = &mut options.depths;
            match (bits.parse().ok().and_then(Depth::new), name) {
                (Some(Depth::Full) | None, _) => set_error(
                    &mut error,
                    format!("--bits {value}: PNG files have 8 or 16"),
                ),
                (depth, None) => depths.every = depth,
                (Some(depth), Some(name)) => {
                    depths.named.insert(name.into(), depth);
                }
            }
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
        } else if matches!(arg, "--displace" | "--detail") {
            let range = match arg {
                "--displace" => Relief::SCALE,
                _ => Relief::DETAIL,
            };
            let value = raw.get(i + 1).and_then(|v| v.parse().ok());
            match value.filter(|x| range.contains(*x)) {
                Some(x) if arg == "--displace" => options.displace = Some(x),
                Some(x) => options.detail = Some(x),
                None => set_error(&mut error, format!("{arg} expects a number, {range}")),
            }
            i += 1;
        } else if arg == "--light" {
            i += 1;
            match raw.get(i).and_then(|v| Light::parse(v)) {
                Some(light) => options.light = light,
                None => set_error(&mut error, format!("--light expects {}", Light::NAMES)),
            }
        } else if arg == "--exposure" {
            i += 1;
            let stops = raw.get(i).and_then(|v| v.parse().ok());
            match stops.filter(|x| Lighting::STOPS.contains(x)) {
                Some(stops) => options.exposure = stops,
                None => set_error(&mut error, "--exposure expects -6 to 6 stops".into()),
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
    if options.normal16 {
        options
            .depths
            .named
            .entry("normal".into())
            .or_insert(Depth::Sixteen);
    }
    (options, args, error)
}
fn png(
    path: &Path,
    dimensions: [u32; 2],
    color: ColorType,
    depth: BitDepth,
    pixels: Vec<u8>,
) -> Result<()> {
    encode(
        fs::File::create(path)?,
        dimensions,
        color,
        depth,
        png::Compression::Fast,
        &pixels,
    )
}
fn encode(
    out: impl Write,
    [w, h]: [u32; 2],
    color: ColorType,
    depth: BitDepth,
    compression: png::Compression,
    pixels: &[u8],
) -> Result<()> {
    let mut out = BufWriter::new(out);
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(color);
    encoder.set_depth(depth);
    encoder.set_compression(compression);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()?;
    out.flush()?;
    Ok(())
}
fn write(path: &Path, image: Image) -> Result<()> {
    let (color, depth) = match image.format {
        Format::Gray8 => (ColorType::Grayscale, BitDepth::Eight),
        Format::Gray16 => (ColorType::Grayscale, BitDepth::Sixteen),
        Format::Rgb8 => (ColorType::Rgb, BitDepth::Eight),
        Format::Rgb16 => (ColorType::Rgb, BitDepth::Sixteen),
        Format::Rgba8 => (ColorType::Rgba, BitDepth::Eight),
        Format::Rgba16 => (ColorType::Rgba, BitDepth::Sixteen),
    };
    png(path, image.dimensions, color, depth, image.bytes)
}
// A target of the wrong kind is a usage error, not an engine failure.
fn usage<T>(result: std::result::Result<T, matdesk::Error>) -> Result<T> {
    result.map_err(|e| e.to_string().into())
}
use matdesk::inspect::{Camera, Material, Relief, View};
fn inspect(file: &str, args: &[String], opts: &Options, workspace: &mut Workspace) -> Result<()> {
    let [name, width, rest @ ..] = args else {
        return Err("expected VIEW WIDTH [HEIGHT] OUTPUT.png".into());
    };
    let (height, path, options) = match rest {
        [height, path, tail @ ..] if tail.is_empty() || tail.len() == 3 => {
            (Some(height), path, tail)
        }
        [path, tail @ ..] => (None, path, tail),
        _ => return Err("expected output path".into()),
    };
    if name == "flat" || name == "sprite" {
        if !options.is_empty() {
            return Err(
                format!("{name} looks straight at the tile and takes no YAW PITCH ZOOM").into(),
            );
        }
        if name == "sprite" {
            return sprite_on_grounds(file, [Some(width), height], path, opts, workspace);
        }
        return flat(file, [Some(width), height], path, opts, workspace);
    }
    let height = height.unwrap_or(width);
    if name == "model" {
        let dims = [width.parse()?, height.parse()?];
        return on_model(file, dims, path, options, opts, workspace);
    }
    let view = view_of(name).ok_or("expected flat|sprite|sphere|cube|plane|tiled|quad|model")?;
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
    let session = load(file, opts, workspace, Some(path))?;
    let (image, elapsed) = viewed(session, view, dims, camera, opts)?;
    let [w, h] = image.dimensions;
    iteration::publish(path, opts, |p| write(p, image))?;
    println!("{name} {w}x{h} -> {path} (render {elapsed:.2?})");
    Ok(())
}
fn view_of(name: &str) -> Option<View> {
    Some(match name {
        "sphere" => View::Sphere,
        "cube" => View::Cube,
        "plane" => View::Plane,
        "tiled" => View::Tiled,
        "quad" => View::Quad,
        _ => return None,
    })
}
/// A tile on a shape, and how long drawing it took.
fn viewed(
    session: &mut Session,
    view: View,
    dims: [u32; 2],
    camera: Camera,
    opts: &Options,
) -> Result<(Image, std::time::Duration)> {
    if !dims.iter().all(|n| (1..=4096).contains(n)) {
        return Err("panel dimensions must be 1..=4096".into());
    }
    let maps = session.maps();
    let seams = session.seams(&maps);
    let volume = session.volume();
    let mut relief = session.relief();
    relief.scale = opts.displace.unwrap_or(relief.scale);
    relief.detail = opts.detail.unwrap_or(relief.detail);
    let run = session.evaluate_outputs(&maps, dims[0], dims[1])?;
    warn(&run, &seams, opts);
    let mat = Material::new(&run)?
        .with_volume(volume)
        .with_relief(relief)
        .with_light(opts.lighting());
    let start = std::time::Instant::now();
    let bytes = mat.render_rect(view, dims, camera)?;
    let image = Image {
        dimensions: dims.map(|n| if view == View::Quad { 2 * n } else { n }),
        format: Format::Rgb8,
        bytes,
    };
    Ok((image, start.elapsed()))
}
/// Pixels that maps need to look sharp on a model in a picture of this size.
fn texels(side: u32, zoom: f64) -> u32 {
    ((2. * f64::from(side) * zoom) as u32).clamp(512, 4096)
}
/// The maps of a graph on the model that they are made for.
fn on_model(
    file: &str,
    dims: [u32; 2],
    path: &str,
    camera: &[String],
    opts: &Options,
    workspace: &mut Workspace,
) -> Result<()> {
    if !dims.iter().all(|n| (1..=4096).contains(n)) {
        return Err("panel dimensions must be 1..=4096".into());
    }
    if opts.displace.is_some() || opts.detail.is_some() {
        return Err("--displace and --detail change views of a tile, not of a model".into());
    }
    let shot = match camera {
        [] => None,
        [yaw, pitch, zoom] => Some(Shot {
            zoom: zoom.parse()?,
            ..Shot::from(yaw.parse()?, pitch.parse()?)
        }),
        _ => return Err("expected YAW PITCH ZOOM".into()),
    };
    if shot.is_none() && dims[0] != dims[1] {
        return Err("four sides are square; give one size, or YAW PITCH ZOOM".into());
    }
    let bytes = |session: &mut Session| -> Result<Image> {
        let size = texels(dims[0].max(dims[1]), shot.map_or(1., |s| f64::from(s.zoom)));
        let dressed = session.dress([size; 2])?.with_light(opts.lighting());
        let (bytes, dimensions) = match shot {
            Some(shot) => (dressed.render(dims, shot)?, dims),
            None => (dressed.round(dims[0])?, dims.map(|n| 2 * n)),
        };
        Ok(Image {
            dimensions,
            format: Format::Rgb8,
            bytes,
        })
    };
    let image = match opts.on.is_empty() {
        true => bytes(load(file, opts, workspace, Some(path))?)?,
        false => choices::sheet(file, path, opts, workspace, bytes)?,
    };
    let dims = image.dimensions;
    iteration::publish(path, opts, |p| write(p, image))?;
    println!("model {}x{} -> {path}", dims[0], dims[1]);
    Ok(())
}
/// What a model file holds, in words and as a picture.
fn describe(file: &str, output: &[String]) -> Result<()> {
    let model = Arc::new(Model::open(Path::new(file), "")?);
    print!("{}", model.report());
    match output {
        [] => {}
        [path] => {
            const SIDE: u32 = 640;
            let pixels = model.sheet(SIDE)?;
            let dims = [2 * SIDE; 2];
            png(
                Path::new(path),
                dims,
                ColorType::Rgb,
                BitDepth::Eight,
                pixels,
            )?;
            println!("Colors: {}", legend(&model));
        }
        _ => return Err("usage: matdesk MODEL.glb --model [OUTPUT.png]".into()),
    }
    Ok(())
}
/// Which slot has which color in the pictures of a bare model.
fn legend(model: &Model) -> String {
    let pairs = model.slots().iter().zip(model.colors());
    let pairs: Vec<_> = pairs
        .map(|(slot, color)| format!("{slot} {color}"))
        .collect();
    pairs.join(", ")
}
/// Pixels of a picture seen straight on. Without a height it keeps the proportions of the
/// surface.
fn straight(session: &Session, size: [Option<&String>; 2]) -> Result<[u32; 2]> {
    let number = |side: Option<&String>| side.map(|n| n.parse::<u32>()).transpose();
    let width = number(size[0])?.unwrap_or(0);
    let aspect = session.surface().map_or(1., |surface| surface.aspect());
    let height = number(size[1])?.unwrap_or(((f64::from(width) / aspect).round() as u32).max(1));
    if ![width, height].iter().all(|n| (1..=8192).contains(n)) {
        return Err(format!("1..=8192 pixels per side, not {width}x{height}").into());
    }
    Ok([width, height])
}
/// Color and opacity of a graph, and nothing else that it may have.
fn sprite_run<'a>(session: &'a mut Session, [w, h]: [u32; 2], opts: &Options) -> Result<Run<'a>> {
    if session.model().is_some() {
        return Err("a graph made for a model has no sprite; use --pbr".into());
    }
    let has = |name: &&str| session.graph().contains(name);
    let targets: Vec<_> = ["base_color", "opacity"].into_iter().filter(has).collect();
    if !targets.contains(&"base_color") {
        return Err("a sprite needs out base_color, and out opacity to cut it out".into());
    }
    let run = session.evaluate_outputs(&targets, w, h)?;
    warn(&run, &[], opts);
    Ok(run)
}
fn sprite_picture(session: &mut Session, size: [u32; 2], opts: &Options) -> Result<Image> {
    let run = sprite_run(session, size, opts)?;
    Ok(mcp::on_grounds(&usage(export::Sprite::new(&run))?, |i| i))
}
fn sprite_on_grounds(
    file: &str,
    size: [Option<&String>; 2],
    path: &str,
    opts: &Options,
    workspace: &mut Workspace,
) -> Result<()> {
    if opts.displace.is_some() || opts.detail.is_some() {
        return Err("--displace and --detail change 3D views, not sprite".into());
    }
    let session = load(file, opts, workspace, Some(path))?;
    let size = straight(session, size)?;
    let image = sprite_picture(session, size, opts)?;
    let [w, h] = image.dimensions;
    iteration::publish(path, opts, |p| write(p, image))?;
    println!("sprite {w}x{h} -> {path}");
    Ok(())
}
/// The lit tile seen straight on, as large as asked and in its real proportions.
fn flat(
    file: &str,
    size: [Option<&String>; 2],
    path: &str,
    opts: &Options,
    workspace: &mut Workspace,
) -> Result<()> {
    if opts.displace.is_some() || opts.detail.is_some() {
        return Err("--displace and --detail change 3D views, not flat".into());
    }
    let session = load(file, opts, workspace, Some(path))?;
    let size = straight(session, size)?;
    let image = seen_straight(session, size, opts)?;
    iteration::publish(path, opts, |p| write(p, image))?;
    println!("flat {}x{} -> {path}", size[0], size[1]);
    Ok(())
}
fn seen_straight(
    session: &mut Session,
    [width, height]: [u32; 2],
    opts: &Options,
) -> Result<Image> {
    let maps = session.maps();
    let seams = session.seams(&maps);
    let volume = session.volume();
    let run = session.evaluate_outputs(&maps, width, height)?;
    warn(&run, &seams, opts);
    let material = export::Material::new(&run)?.with_volume(volume);
    Ok(material.with_light(opts.lighting()).preview())
}
fn steps(file: &str, args: &[String], opts: &Options, workspace: &mut Workspace) -> Result<()> {
    const USAGE: &str = "usage: matdesk FILE --steps SIZE [OUTPUT.png] [--json]";
    let json = args.last().is_some_and(|s| s == "--json");
    let (size, path) = match &args[..args.len() - usize::from(json)] {
        [size] => (size, None),
        [size, path] if !path.starts_with("--") => (size, Some(path.as_str())),
        _ => return Err(USAGE.into()),
    };
    if opts.compare.is_some() || (opts.watch && path.is_none()) {
        return Err("expected a PNG render".into());
    }
    let size: u32 = size.parse().map_err(|_| USAGE)?;
    if !(32..=1024).contains(&size) {
        return Err("steps are 32..=1024 texels wide".into());
    }
    let steps = load(file, opts, workspace, path)?.steps(size, size)?;
    if let Some(path) = path {
        let sheet = steps.sheet().ok_or("no step has a picture")?;
        iteration::publish(path, opts, |p| write(p, sheet))?;
    }
    if json {
        println!("{}", steps.to_json());
    } else {
        print!("{steps}");
    }
    Ok(())
}
/// Successful renders that are probably not what was meant go to stderr.
fn warn(run: &Run, seams: &[matdesk::Warning], opts: &Options) {
    for warning in run.warnings().iter().chain(seams) {
        if let Some(said) = &opts.said
            && !said
                .lock()
                .expect("no panic while held")
                .insert(warning.to_json())
        {
            continue;
        }
        match opts.error_format {
            ErrorFormat::Text => eprintln!("matdesk: warning: {warning}"),
            ErrorFormat::Json => eprintln!("{{\"warning\":{}}}", warning.to_json()),
        }
    }
}
fn export(
    run: &Run,
    layout: &export::Layout,
    size: [u32; 2],
    (manifest, volume, model): (&str, matdesk::Volume, bool),
    dir: &Path,
    opts: &Options,
) -> Result<()> {
    let material = usage(export::Material::new(run))?.with_volume(volume);
    fs::create_dir_all(dir)?;
    let mut pictures: Vec<PictureJob> = vec![];
    for file in &layout.files {
        let make = || file.image(run, Some(&material), size, &opts.depths);
        pictures.push((file.stem.clone(), Box::new(make)));
    }
    let preview = || Ok((material.preview(), vec![]));
    if !model {
        pictures.push(("preview".into(), Box::new(preview)));
    }
    for saved in save_all(dir, pictures) {
        for note in saved?.notes {
            println!("{note}");
        }
    }
    fs::write(dir.join("material.json"), manifest)?;
    Ok(())
}
/// A file name without its ending, and how to make the picture and what to say about it.
type PictureJob<'a> = (
    String,
    Box<dyn Fn() -> std::result::Result<(Image, Vec<String>), String> + Send + Sync + 'a>,
);
struct Saved {
    file: String,
    bits: u32,
    notes: Vec<String>,
}
/// Maps of two material slots never go into one folder.
fn one_folder_each(folders: &[String]) -> Result<()> {
    match matdesk::repeated(folders) {
        Some(name) => Err(format!(
            "two material slots would be saved in the folder {name:?}; rename one in the 3D program"
        )
        .into()),
        None => Ok(()),
    }
}
/// Make pictures and write them side by side, because packing a PNG takes one worker long.
/// At most four at a time, which bounds the memory. Results keep the order.
fn save_all(dir: &Path, pictures: Vec<PictureJob>) -> Vec<std::result::Result<Saved, String>> {
    let stems: Vec<_> = pictures.iter().map(|(stem, _)| stem.clone()).collect();
    if let Some(stem) = matdesk::repeated(&stems) {
        return vec![Err(format!(
            "two pictures would be {stem}.png; rename one step"
        ))];
    }
    let save = |(stem, make): &PictureJob| {
        if let Some(why) = matdesk::refused(stem.rsplit('/').next().unwrap_or(stem)) {
            return Err(format!("{stem}.png: {why}; rename that step"));
        }
        let (image, notes) = make()?;
        let (file, bits) = (format!("{stem}.png"), image.format.bits());
        write(&dir.join(&file), image).map_err(|e| e.to_string())?;
        Ok(Saved { file, bits, notes })
    };
    let engine = matdesk::EngineConfig::current();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(vec![]);
    let work = || {
        loop {
            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some(picture) = pictures.get(i) else {
                return;
            };
            let saved = save(picture);
            done.lock().expect("no panic while held").push((i, saved));
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..engine.threads.min(4).min(pictures.len()) {
            scope.spawn(|| engine.run(work));
        }
        work();
    });
    let mut done = done.into_inner().expect("no panic while held");
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, saved)| saved).collect()
}
/// The main colors of a picture as graph text, from dark to light.
fn colors(rgb: &[u8], count: usize) -> String {
    let palette = matdesk::palette(rgb, count);
    let (mut list, mut stops, mut below) = (String::new(), String::new(), 0.);
    for ([r, g, b], share) in &palette {
        list += &format!("srgb({r},{g},{b}) {:.0}%\n", 100. * share);
        // Each color sits in the middle of its share.
        let stop = format!("{:.2}", below + share / 2.);
        stops += &format!(",{},srgb({r},{g},{b})", stop.trim_start_matches('0'));
        below += share;
    }
    if palette.len() > 1 {
        list +=
            &format!("In these shares, on any gray field x: gradient_stops(equalize(x){stops})\n");
    }
    list
}

fn render(args: &[String], opts: &Options, workspace: &mut Workspace) -> Result<()> {
    if !opts.on.is_empty() {
        if opts.watch && opts.on.len() > 1 {
            return Err("--watch follows one model".into());
        }
        match args {
            [_, flag, .., dir] if flag == "--pbr" && args.len() == 5 => {
                return choices::export(args, dir, opts, workspace);
            }
            [_, flag, view, ..] if flag == "--view" && view == "model" => {}
            _ => return Err("--on belongs to --pbr and --view model; elsewhere choose one model with --set model=FILE.glb".into()),
        }
    }
    if args == ["--help"] || args == ["-h"] {
        println!("{HELP}");
        return Ok(());
    }
    if args == ["--version"] || args == ["-V"] {
        println!("matdesk {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if opts.crop.is_some() && opts.compare.is_none() {
        return Err("--crop requires --compare".into());
    }
    let discovery = args
        .first()
        .is_some_and(|s| matches!(s.as_str(), "--nodes" | "--inspect"));
    let interface = args.get(1).is_some_and(|s| s == "--interface");
    if args.get(1).is_some_and(|s| s == "--final") || args == ["--final", "help"] {
        return final_cli::shoot(args, opts, workspace);
    }
    if discovery && !opts.sets.is_empty() {
        return Err("--set requires a graph".into());
    }
    if (discovery || interface) && (opts.watch || opts.compare.is_some()) {
        return Err("expected a PNG render".into());
    }
    let sheet = args
        .get(1)
        .is_some_and(|s| matches!(s.as_str(), "--view" | "--steps"));
    let saved = opts.depths.every.is_some() || !opts.depths.named.is_empty();
    if saved && (discovery || interface || sheet) {
        return Err("--bits applies to --pbr or one node".into());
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
        let (name, json) = match args {
            [_, name] => (name, false),
            [_, name, flag] if flag == "--json" => (name, true),
            _ => return Err("usage: matdesk --inspect NAME [--json]".into()),
        };
        let entry = matdesk::discovery::inspect(name)
            .ok_or_else(|| format!("unknown node {name}; try --nodes"))?;
        if json {
            println!("{}", entry.to_json());
        } else {
            print!("{}", entry.documentation());
        }
        return Ok(());
    }
    if let [file, flag, count @ ..] = args
        && flag == "--palette"
    {
        const USAGE: &str = "usage: matdesk PHOTO --palette [COUNT], COUNT from 2 to 12";
        let count = match count {
            [] => 6,
            [count] => count.parse().map_err(|_| USAGE)?,
            _ => return Err(USAGE.into()),
        };
        if !(2..=12).contains(&count) {
            return Err(USAGE.into());
        }
        let photo = iteration::Image::read(Path::new(file))?;
        print!("{}", colors(&photo.rgb, count));
        return Ok(());
    }
    if let [file, flag, json @ ..] = args
        && flag == "--interface"
    {
        if !matches!(json, [] | [_]) || json.first().is_some_and(|s| s != "--json") {
            return Err("usage: matdesk FILE --interface [--json]".into());
        }
        let session = load(file, opts, workspace, None)?;
        if !json.is_empty() {
            println!("{}", session.interface_json());
            return Ok(());
        }
        println!("{}", session.interface());
        if let Some(s) = session.surface() {
            println!(
                "  surface: {} x {} m, {} m deep",
                s.width, s.height, s.depth
            );
        }
        if let Some(name) = session.wants_model() {
            println!(
                "  {name}: a model with UVs, .glb, .gltf or .obj  --set {name}=FILE.glb, or --on for one or many"
            );
        }
        for p in session.parameters().iter().filter(|p| p.kind.is_some()) {
            let line = format!("  {}: {}  {}", p.name, p.accepts(), p.description);
            println!("{}", line.trim_end());
        }
        return Ok(());
    }
    if let [file, flag, output @ ..] = args
        && flag == "--model"
    {
        return describe(file, output);
    }
    if let [file, flag, rest @ ..] = args
        && flag == "--steps"
    {
        return steps(file, rest, opts, workspace);
    }
    if let [file, flag, rest @ ..] = args
        && flag == "--view"
    {
        return inspect(file, rest, opts, workspace);
    }
    if let [file, flag, rest @ ..] = args
        && flag == "--batch"
    {
        return batch_cli::run(file, rest, opts, workspace);
    }
    if let [file, flag, rest @ ..] = args
        && flag == "--seams"
    {
        return batch_cli::seams(file, rest, opts, workspace);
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
    if target != "--pbr" && opts.request != export::Request::default() {
        return Err("--target, --normals, --gloss and --pack belong to --pbr".into());
    }
    if opts.premultiplied && target != "--sprite" {
        return Err("--premultiplied belongs to --sprite".into());
    }
    if target == "--sprite" && opts.compare.is_some() {
        return Err("--compare expects a picture without alpha; try --view sprite".into());
    }
    if target == "--pbr" && (opts.watch || opts.compare.is_some()) {
        return Err("--pbr requires a one-shot export".into());
    }
    let other = |name: &&String| *name != target && !opts.normal16;
    if target != "--pbr"
        && let Some(name) = opts.depths.named.keys().find(other)
    {
        return Err(format!("--bits {name}: this saves {target}").into());
    }
    if opts.normal16 && linear {
        return Err("--normal16 expects a normal, not --data".into());
    }
    if linear && opts.compare.is_some() {
        return Err("--compare expects display output".into());
    }
    let session = load(file, opts, workspace, Some(path))?;
    if target == "--sprite" {
        let run = sprite_run(session, [w, h], opts)?;
        let layout = export::Layout::sprite("sprite", opts.premultiplied);
        let (image, _) = layout.files[0].image(&run, None, [w, h], &opts.depths)?;
        iteration::publish(path, opts, |p| write(p, image))?;
    } else if target == "--pbr" {
        export_maps(session, file, [w, h], Path::new(path), opts)?;
    } else {
        let seams = session.seams(&[target]);
        let run = session.evaluate_outputs(&[target], w, h)?;
        warn(&run, &seams, opts);
        if opts.normal16 && run.normal(target).is_none() {
            return Err("expected tangent normal".into());
        }
        // A single node keeps to 8 bits, even height, unless somebody says otherwise.
        let chosen = (opts.depths.named.values().next().copied())
            .or(opts.depths.every)
            .or(run.depth(target));
        let depth = chosen.map_or(Depth::Eight, Depth::in_file);
        iteration::publish(path, opts, |p| {
            let image = if linear {
                export::data(&run, target, depth).map_err(|_| DATA_KIND)?
            } else {
                usage(export::field(&run, target, depth))?
            };
            write(p, image)
        })?
    }
    println!("{target} {w}x{h} -> {path}");
    Ok(())
}
/// The maps of a graph in a folder, or in one for each set of a model.
fn export_maps(
    session: &mut Session,
    file: &str,
    [w, h]: [u32; 2],
    dir: &Path,
    opts: &Options,
) -> Result<()> {
    let maps = session.maps();
    let stem = Path::new(file).file_stem().and_then(|s| s.to_str());
    let name = session.name().or(stem.filter(|s| *s != "-"));
    let layout = export::Layout::new(&opts.request, name.unwrap_or("material"), &maps)?;
    let roles: Vec<_> = layout.files.iter().map(|f| f.role.as_str()).collect();
    let mut named = opts.depths.named.keys();
    if let Some(name) = named.find(|n| !roles.contains(&n.as_str())) {
        return Err(format!("--bits {name}: expected one of {}", roles.join(", ")).into());
    }
    let seams = session.seams(&maps);
    let own = maps.clone();
    let mut targets = maps;
    for source in opts.request.packs.iter().flat_map(|p| p.sources()) {
        if session.graph().contains(source) && !targets.contains(&source) {
            targets.push(source);
        }
    }
    let volume = session.volume();
    let sets = session.model().map_or(vec![], |model| model.sets());
    one_folder_each(&sets.iter().map(|set| set.folder()).collect::<Vec<_>>())?;
    let waits = !sets.is_empty() && matdesk::Dressed::waits(sets.len(), [w, h]);
    let mut runs = vec![];
    session.each_set(|session, i| {
        let manifest = session.manifest(w, h, &opts.depths, &layout);
        let run = session.evaluate_outputs(&targets, w, h)?;
        warn(&run, &seams, opts);
        if waits {
            runs.push(run.only(&own));
        }
        // Each set has its own directory, named like its slot.
        let folder = sets.get(i).map_or(String::new(), |set| set.folder());
        if !folder.is_empty() {
            println!("{folder}");
        }
        let dir = dir.join(folder);
        let model = !sets.is_empty();
        export(
            &run,
            &layout,
            [w, h],
            (&manifest, volume, model),
            &dir,
            opts,
        )
    })?;
    if !sets.is_empty() {
        const SIDE: u32 = 640;
        let dressed = match waits {
            true => session.dress_in(runs)?,
            false => session.dress([texels(SIDE, 1.); 2])?,
        };
        let shown = dressed.round(SIDE)?;
        let file = dir.join("preview.png");
        png(&file, [2 * SIDE; 2], ColorType::Rgb, BitDepth::Eight, shown)?;
    }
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
/// Run `work` and list what took longest: whole operations first, then single steps.
fn timings(work: impl FnOnce() -> Result<()>) -> Result<()> {
    const LINES: usize = 12;
    let started = std::time::Instant::now();
    let (result, mut steps) = matdesk::timings::timed(work);
    let total = started.elapsed().as_secs_f64();
    let threads = EngineConfig::current().threads;
    let sum: f64 = steps.iter().map(|s| s.took.as_secs_f64()).sum();
    eprint!(
        "{total:.2} s with {threads} threads, {sum:.2} s of it in {} steps",
        steps.len()
    );
    // Linux knows the most memory that the program had.
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let peak = status.lines().find_map(|l| l.strip_prefix("VmHWM:"));
    if let Some(kib) = peak.and_then(|l| l.trim().strip_suffix(" kB")?.parse::<f64>().ok()) {
        eprint!(", {:.0} MiB at most", kib / 1024.);
    }
    eprintln!();
    let mut kinds = std::collections::BTreeMap::<&str, (f64, usize)>::new();
    for step in &steps {
        let kind = kinds.entry(&step.operation).or_default();
        *kind = (kind.0 + step.took.as_secs_f64(), kind.1 + 1);
    }
    let mut kinds: Vec<_> = kinds.into_iter().collect();
    kinds.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
    for (kind, (took, count)) in kinds.iter().take(LINES) {
        eprintln!("{took:8.3} s  {kind} x{count}");
    }
    steps.sort_by_key(|s| std::cmp::Reverse(s.took));
    for step in steps.iter().take(LINES) {
        let [w, h] = step.size;
        let place = match (&step.graph, step.line) {
            (Some(graph), Some(line)) => format!(", {graph} line {line}"),
            (None, Some(line)) => format!(", line {line}"),
            _ => String::new(),
        };
        let took = step.took.as_secs_f64();
        eprintln!(
            "{took:8.3} s  {} {} {w}x{h}{place}",
            step.step, step.operation
        );
    }
    result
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
            let run = || match args.as_slice() {
                [flag, folder] if flag == "--mcp" => mcp::serve(Path::new(folder), &options),
                [flag] if flag == "--mcp" => mcp::serve_at_home(&options),
                [flag, ..] if flag == "--mcp" => Err("usage: matdesk --mcp [FOLDER]".into()),
                _ if options.timings => timings(|| iteration::execute(&args, &options)),
                _ => iteration::execute(&args, &options),
            };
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
