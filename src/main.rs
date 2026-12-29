use png::{BitDepth, ColorType};
use std::{
    env, fs,
    io::{self, BufWriter, Read, Write},
    path::Path,
    process::ExitCode,
};
use strata::{Run, Session, linear_to_srgb, shade};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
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
    if let Some(f) = run.get(name) {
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
        let f = run.normal(name).ok_or("missing map")?;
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
const MAPS: [&str; 6] = [
    "base_color",
    "normal",
    "ao",
    "roughness",
    "metallic",
    "height",
];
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
fn render() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [file, target, width, height, path] = args.as_slice() else {
        return Err("usage: strata FILE|- NODE WIDTH HEIGHT OUTPUT.png | strata FILE|- --pbr WIDTH HEIGHT DIR".into());
    };
    let (w, h) = (width.parse::<u32>()?, height.parse::<u32>()?);
    if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
        return Err("dimensions must be 1..=8192".into());
    }
    let source = if file == "-" {
        let mut s = String::new();
        io::stdin().read_to_string(&mut s)?;
        s
    } else {
        fs::read_to_string(file)?
    };
    let mut session = Session::default();
    session.apply(&source)?;
    if target == "--pbr" {
        export(&session.evaluate(&MAPS, w, h)?, Path::new(path))?
    } else {
        map(&session.evaluate(&[target], w, h)?, target, Path::new(path))?
    }
    println!("{target} {w}x{h} -> {path}");
    Ok(())
}
fn main() -> ExitCode {
    match render() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("strata: {e}");
            ExitCode::FAILURE
        }
    }
}
