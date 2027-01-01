//! A material held open for a web page: load a graph, set its parameters, get a picture.
//! Only a wrapper. Every pixel comes from the same engine as in the program.
//!
//! The page and this side share one buffer. The page asks for room with `room`, writes text
//! there and calls a function; the answer lies at `answer` with the length that `length`
//! tells, until the next call. Functions give 0, or 1 where the answer is an error message.
use matdesk::{
    EngineConfig, Parameter, ParameterKind, Session,
    export::{self, Image},
    inspect::{self, Camera, View},
};
use std::cell::RefCell;

#[derive(Default)]
struct Page {
    session: Session,
    threads: usize,
    room: Vec<u8>,
    answer: Vec<u8>,
}
thread_local! {
    static PAGE: RefCell<Page> = RefCell::new(Page { threads: 1, ..Page::default() });
}

fn reply(work: impl FnOnce(&mut Session, &str) -> Result<Vec<u8>, String>) -> u32 {
    PAGE.with_borrow_mut(|page| {
        let Page {
            session,
            threads,
            room,
            answer,
        } = page;
        let done = std::str::from_utf8(room)
            .map_err(|e| e.to_string())
            .and_then(|text| EngineConfig::new(*threads).run(|| work(session, text)));
        let failed = done.is_err();
        *answer = done.unwrap_or_else(String::into_bytes);
        u32::from(failed)
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn room(len: usize) -> *mut u8 {
    PAGE.with_borrow_mut(|page| {
        page.room.clear();
        page.room.resize(len, 0);
        page.room.as_mut_ptr()
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn answer() -> *const u8 {
    PAGE.with_borrow(|page| page.answer.as_ptr())
}
#[unsafe(no_mangle)]
pub extern "C" fn length() -> usize {
    PAGE.with_borrow(|page| page.answer.len())
}
/// More than one works only in a build with threads.
#[unsafe(no_mangle)]
pub extern "C" fn threads(count: usize) {
    PAGE.with_borrow_mut(|page| page.threads = count.max(1));
}
/// Megabytes of results to keep between pictures.
#[unsafe(no_mangle)]
pub extern "C" fn keep(megabytes: usize) {
    PAGE.with_borrow_mut(|page| page.session.set_cache_budget(megabytes << 20));
}

/// Open the graph in the shared text. The answer lists its parameters, one to a line: name,
/// kind, lowest, highest, default and description between tabs. Colors come as `#rrggbb`
/// where they are written as `srgb(r,g,b)`.
#[unsafe(no_mangle)]
pub extern "C" fn load() -> u32 {
    reply(|session, text| {
        session
            .replace_inline(text, &[])
            .map_err(|e| e.to_string())?;
        let lines: Vec<String> = session.parameters().iter().map(line).collect();
        Ok(lines.join("\n").into_bytes())
    })
}
fn line(parameter: &Parameter) -> String {
    let kind = match parameter.kind {
        Some(ParameterKind::Integer) => "int",
        Some(ParameterKind::Color) => "color",
        Some(ParameterKind::Number) | None => "number",
        Some(_) => "other",
    };
    let [low, high] = parameter.range.map_or(["", ""].map(String::from), |r| {
        [r.min(), r.max()].map(|end| end.map_or(String::new(), |(x, _)| x.to_string()))
    });
    let default = hex(&parameter.default).unwrap_or_else(|| parameter.default.clone());
    [
        &parameter.name,
        kind,
        &low,
        &high,
        &default,
        &parameter.description,
    ]
    .join("\t")
}
fn hex(color: &str) -> Option<String> {
    let bytes = color.strip_prefix("srgb(")?.strip_suffix(')')?.split(',');
    let bytes: Result<Vec<u8>, _> = bytes.map(|x| x.trim().parse()).collect();
    match bytes.ok()?[..] {
        [r, g, b] => Some(format!("#{r:02x}{g:02x}{b:02x}")),
        _ => None,
    }
}

/// Change parameters: lines of `name=value` in the shared text, values as in a graph.
#[unsafe(no_mangle)]
pub extern "C" fn set() -> u32 {
    reply(|session, text| {
        let edits: Vec<(String, String)> = text
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(name, value)| (name.into(), value.into()))
            .collect();
        session.set_parameters(&edits).map_err(|e| e.to_string())?;
        Ok(vec![])
    })
}

/// The material from maps of `size` texels a side, as the program's `--view` shows it. The
/// answer is a square of `width` pixels with four bytes each, for a canvas.
#[unsafe(no_mangle)]
pub extern "C" fn picture(
    view: u32,
    size: u32,
    width: u32,
    yaw: f32,
    pitch: f32,
    zoom: f32,
) -> u32 {
    reply(|session, _| {
        let (relief, ior) = (session.relief(), session.volume().ior);
        let view = match view {
            0 => View::Sphere,
            1 => View::Cube,
            2 => View::Plane,
            _ => View::Tiled,
        };
        let maps = session.maps();
        let run = session
            .evaluate_outputs(&maps, size, size)
            .map_err(|e| e.to_string())?;
        let rgb = inspect::Material::new(&run)
            .and_then(|material| {
                let material = material.with_relief(relief).with_ior(ior);
                material.render(view, width, Camera { yaw, pitch, zoom })
            })
            .map_err(|e| e.to_string())?;
        let mut rgba = Vec::with_capacity(rgb.len() / 3 * 4);
        for [r, g, b] in rgb.as_chunks::<3>().0 {
            rgba.extend([*r, *g, *b, 255]);
        }
        Ok(rgba)
    })
}

/// The samples of the map that the shared text names, 16 bits each, as `--bits 16` saves
/// them. Pages don't use it: it is for comparing with the program.
#[unsafe(no_mangle)]
pub extern "C" fn samples(size: u32) -> u32 {
    reply(|session, name| {
        let run = session
            .evaluate_outputs(&[name], size, size)
            .map_err(|e| e.to_string())?;
        let Image { bytes, .. } =
            export::field(&run, name, matdesk::Depth::Sixteen).map_err(|e| e.to_string())?;
        Ok(bytes)
    })
}
