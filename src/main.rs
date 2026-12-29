use std::{
    env, fs,
    io::{self, BufWriter, Read, Write},
    process::ExitCode,
};
use strata::Session;

fn render() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [file, target, width, height, path] = args.as_slice() else {
        return Err("usage: strata FILE|- NODE WIDTH HEIGHT OUTPUT.png".into());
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
    let run = session.evaluate(&[target], w, h)?;
    let pixels: Vec<u8> = run
        .get(target)
        .unwrap()
        .pixels()
        .iter()
        .map(|p| (p.clamp(0., 1.) * 255.).round() as u8)
        .collect();
    let mut out = BufWriter::new(fs::File::create(path)?);
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    out.flush()?;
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
