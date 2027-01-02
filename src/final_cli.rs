//! `FILE --final`: the finished picture on the command line.
use crate::{Options, Result, iteration, load};
use ::png::{BitDepth, ColorType};
use matdesk::{
    Session,
    render::{Maps, Settings, Studio},
};
use std::{
    io::{IsTerminal as _, Write as _},
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};

pub const SETTINGS: &str = "Settings of --final, as NAME=VALUE:
  yaw pitch       Where the eye stands around the thing, in degrees: 0 0 is level in front
  lens            Focal length in mm on a 36 mm picture; 24 is wide, 60 usual, 120 flat
  frame           Slots or objects of a model to fill the picture with: frame=Body,Lid
  zoom            2 is twice as near, 0.5 half as near
  shift           Moves the picture right and up, in shares of its width: shift=.1,0
  target distance Middle of the picture as X,Y,Z and how far the eye is, in meters
  fstop focus     Blur before and behind what is sharp: 2.8 much, 11 little, off none;
                  focus in meters, what stands in the middle by default
  lamp            yaw:,pitch:,strength:,kelvin:,size:,distance:,width:,height: with commas.
                  Strength 1 makes white just white. Small or far lamps make hard shadows.
                  Repeatable; the first one replaces the usual two. lamps=off for none
  sky             studio, day, overcast, evening, none or a .hdr file
  sky_strength sky_yaw
  backdrop        on or off: a gray floor and wall behind the thing
  exposure        In stops: 1 is twice as bright
  tone            film, or linear to compare numbers
  samples         128; more are cleaner and take as much longer
  denoise         on or off
  bounces         8
  shape           sphere, ground or wall, for a tile. Glass wants light behind it:
                  shape=wall sky=overcast
  displace        Relief of a tile: 1 is the real depth
  maps            Size of the maps in pixels, or the folder of an export with --pbr";

/// The settings, and where the maps come from.
pub struct Asked {
    settings: Settings,
    maps: Option<Source>,
}
pub fn read(pairs: &[String]) -> Result<Asked> {
    let mut asked = Asked {
        settings: Settings::default(),
        maps: None,
    };
    for pair in pairs {
        let (key, value) = pair
            .split_once('=')
            .ok_or_else(|| format!("{pair}: expected NAME=VALUE; see --final help"))?;
        match key {
            "maps" => asked.maps = Some(Source::parse(value, |name| Ok(name.into()))?),
            _ => (asked.settings).set(key, value, |name| Ok(PathBuf::from(name)))?,
        }
    }
    Ok(asked)
}

pub fn shoot(args: &[String], opts: &Options, workspace: &mut iteration::Workspace) -> Result<()> {
    let [file, _, width, height, path, pairs @ ..] = args else {
        if args.iter().any(|a| a == "help") {
            println!("{SETTINGS}");
            return Ok(());
        }
        return Err("usage: matdesk FILE --final WIDTH HEIGHT OUTPUT.png [NAME=VALUE...]".into());
    };
    let size: [u32; 2] = [width.parse()?, height.parse()?];
    if !size.iter().all(|n| (1..=8192).contains(n)) {
        return Err("a picture has 1..=8192 pixels to each side".into());
    }
    if opts.displace.is_some()
        || opts.detail.is_some()
        || opts.lighting() != matdesk::Light::Front.into()
    {
        return Err(
            "--displace, --detail, --light and --exposure belong to --view; see --final help"
                .into(),
        );
    }
    if opts.depths.every.is_some() || !opts.depths.named.is_empty() {
        return Err("--bits applies to --pbr or one node".into());
    }
    let asked = read(pairs)?;
    let session = load(file, opts, workspace, Some(path))?;
    let (pixels, told) = picture(session, size, asked)?;
    iteration::publish(path, opts, |p| {
        crate::png(p, size, ColorType::Rgb, BitDepth::Eight, pixels)
    })?;
    println!("{}", told.used);
    println!(
        "final {}x{} -> {path} (maps {:.1?}, light {:.1?})",
        size[0], size[1], told.maps, told.light
    );
    Ok(())
}
/// What a finished picture says about itself.
pub struct Told {
    pub used: String,
    maps: Duration,
    light: Duration,
}
pub fn picture(session: &mut Session, size: [u32; 2], asked: Asked) -> Result<(Vec<u8>, Told)> {
    let Asked { settings, maps } = asked;
    let start = Instant::now();
    let maps = maps.unwrap_or(Source::Made(usual(size)));
    let studio = studio(session, &settings, &maps)?;
    let ready = start.elapsed();
    let shown = Mutex::new(0);
    let watch = |done: Option<f32>| {
        if let Some(done) = done
            && std::io::stderr().is_terminal()
        {
            let percent = (100. * done) as u32;
            let mut last = shown.lock().unwrap_or_else(|e| e.into_inner());
            if percent > *last {
                *last = percent;
                eprint!("\r{percent}% {}", if percent == 100 { "\n" } else { "" });
                let _ = std::io::stderr().flush();
            }
        }
        true
    };
    let picture = studio.shoot(size, &settings, &watch)?;
    let picture = picture.expect("nobody stops it");
    let told = Told {
        used: picture.used.to_string(),
        maps: ready,
        light: start.elapsed() - ready,
    };
    Ok((picture.pixels, told))
}

/// Where maps come from: made now with so many pixels, or an export that is there.
pub enum Source {
    Made(u32),
    Folder(PathBuf),
}
impl Source {
    pub fn parse(text: &str, folder: impl Fn(&str) -> Result<PathBuf>) -> Result<Self> {
        match text.parse::<u32>() {
            Ok(n) if (16..=8192).contains(&n) => Ok(Self::Made(n)),
            Ok(_) => Err("maps are 16 to 8192 pixels".into()),
            Err(_) => Ok(Self::Folder(folder(text)?)),
        }
    }
}
/// Pixels that maps need to look sharp in a picture of this size.
pub fn usual(size: [u32; 2]) -> u32 {
    size[0].max(size[1]).clamp(512, 2048)
}

/// The scene with its maps.
pub fn studio(session: &mut Session, settings: &Settings, maps: &Source) -> Result<Studio> {
    let (folder, side) = match maps {
        Source::Folder(folder) => (Some(folder), 1024),
        Source::Made(side) => (None, *side),
    };
    if let Some(model) = session.model() {
        let maps = match folder {
            Some(folder) => {
                let sets = model.sets();
                let place = |i: usize| folder.join(sets[i].folder());
                let read = (0..sets.len()).map(|i| Maps::open(&place(i)));
                read.collect::<std::result::Result<_, _>>()?
            }
            None => session.packed([side; 2])?,
        };
        return Ok(Studio::model(model, maps, session.volume())?);
    }
    let (relief, surface, volume) = (session.relief(), session.surface(), session.volume());
    let run = session.evaluate_outputs(&["height"], side, side)?;
    let height = run.only(&["height"]);
    let maps = match folder {
        Some(folder) => Maps::open(folder)?,
        None => session.packed([side; 2])?.remove(0),
    };
    Ok(Studio::tile(
        maps, &height, relief, surface, volume, settings,
    )?)
}
