//! Files that arrive broken, by accident or on purpose, end in a message and never in a
//! panic. The same damage every time, so that a failure can be repeated: `MATDESK_DAMAGE=N`
//! tries N versions of each file instead of the usual few.
use matdesk::Session;
use std::{
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
    time::{Duration, Instant},
};

/// Numbers without a pattern (Steele, Lea and Flood, 2014).
struct Dice(u64);
impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((x ^ (x >> 31)) % sides.max(1) as u64) as usize
    }
}

fn damage(sound: &[u8], dice: &mut Dice) -> Vec<u8> {
    let mut data = sound.to_vec();
    for _ in 0..1 + dice.roll(4) {
        // Headers and tables are at the start, so half of the damage goes there.
        let reach = match dice.roll(2) {
            0 => data.len().min(512),
            _ => data.len(),
        };
        let at = dice.roll(reach);
        let long = (1 + dice.roll(40)).min(data.len() - at);
        match dice.roll(7) {
            0 => data[at] ^= 1 << dice.roll(8),
            1 => data[at] = dice.roll(256) as u8,
            2 => {
                let extreme = [0, 0xff, 0x7f, 0x80][dice.roll(4)];
                let end = (at + [2, 4][dice.roll(2)]).min(data.len());
                data[at..end].fill(extreme);
            }
            3 => data.truncate(at + 1),
            4 => drop(data.drain(at..at + long)),
            5 => {
                let part = data[at..at + long].to_vec();
                data.splice(at..at, part);
            }
            // Other numbers in text.
            _ => {
                let digit = data[at..].iter().position(u8::is_ascii_digit);
                let word: &[u8] = [&b"-1"[..], b"0", b"99999999999", b"1e39", b"nan"][dice.roll(5)];
                if let Some(d) = digit {
                    data.splice(at + d..at + d + 1, word.iter().copied());
                }
            }
        }
        if data.is_empty() {
            data.push(0);
        }
    }
    data
}

/// PNG parts carry a checksum, which would hide what lies behind it.
fn sums(data: &mut [u8]) {
    let mut at = 8;
    while let Some(long) = data.get(at..at + 4) {
        let long = u32::from_be_bytes(long.try_into().unwrap()) as usize;
        let Some(end) = at.checked_add(8 + long).filter(|e| e + 4 <= data.len()) else {
            return;
        };
        let sum = data[at + 4..end].iter().fold(!0_u32, |sum, byte| {
            (0..8).fold(sum ^ u32::from(*byte), |s, _| {
                s >> 1 ^ (0xedb8_8320 & (s & 1).wrapping_neg())
            })
        });
        data[end..end + 4].copy_from_slice(&(!sum).to_be_bytes());
        at = end + 4;
    }
}

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("matdesk-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Loads and renders `graph` beside damaged versions of `file`.
fn endure(file: &str, sound: &[u8], graph: &str) {
    let dir = Folder::new(&format!("damaged-{}", file.replace('.', "-")));
    let count: u64 = std::env::var("MATDESK_DAMAGE").map_or(60, |n| n.parse().unwrap());
    let render = |data: &[u8]| {
        fs::write(dir.0.join(file), data).unwrap();
        fs::write(dir.0.join("try.matdesk"), graph).unwrap();
        let mut session = Session::default();
        session.load(dir.0.join("try.matdesk"))?;
        session.evaluate_outputs(&["a"], 24, 16).map(|_| ())
    };
    render(sound).expect("the sound file works");
    let (mut read, mut slowest) = (0, Duration::ZERO);
    for seed in 0..count {
        let mut data = damage(sound, &mut Dice(seed << 20));
        if file.ends_with("png") {
            sums(&mut data);
        }
        let started = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(|| render(&data)));
        slowest = slowest.max(started.elapsed());
        match result {
            Ok(Ok(())) => read += 1,
            Ok(Err(e)) => {
                let text = e.to_string();
                assert!(!text.contains("panicked"), "{file}, version {seed}: {text}");
            }
            Err(_) => panic!("{file}, version {seed} panics"),
        }
    }
    assert!(slowest.as_secs() < 20, "{file} takes {slowest:?}");
    // Neither all fine nor all refused at the door.
    assert!(read < count, "{file}: no damage was noticed");
}

#[test]
fn pictures() {
    let png = include_bytes!("../docs/images/matdesk.png");
    endure("a.png", png, "a=image(\"a.png\",output=value)");
    let jpeg = include_bytes!("../docs/images/extinguisher.jpg");
    endure("a.jpg", jpeg, "a=image(\"a.jpg\",output=value)");
}

#[test]
fn drawings_and_fonts() {
    let markup = include_bytes!("../examples/art/handling.svg");
    endure("a.svg", markup, "a=svg(\"a.svg\")");
    let font = include_bytes!("../fonts/cairo-bold.ttf");
    endure("a.ttf", font, "a=text(\"Abg سلام\",font=\"a.ttf\")");
}

#[test]
fn models() {
    let graph = |file: &str| format!("m=model(\"{file}\"); a=model_edges(m)*model_ao(m,rays=4)");
    let glb = include_bytes!("../examples/models/drum.glb");
    endure("a.glb", glb, &graph("a.glb"));
    let obj =
        b"o A\nusemtl M\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n\
        vn 0 0 1\nf 1/1/1 2/2/1 3/3/1 4/4/1\nf -4/1 -2/3 -1/4\n";
    endure("a.obj", obj, &graph("a.obj"));
    let high = "m=model(block,high=\"b.obj\"); a=model_relief(m)*model_ao(m,rays=4)";
    endure("b.obj", obj, high);
}

#[test]
fn graphs() {
    for sound in [
        &include_bytes!("../examples/weathered_steel.matdesk")[..],
        include_bytes!("../examples/marble/slab.matdesk"),
    ] {
        let name = "a.matdesk";
        let dir = Folder::new(&format!("damaged-text-{}", sound.len()));
        for seed in 0..300 {
            let data = damage(sound, &mut Dice(seed << 20));
            fs::write(dir.0.join(name), &data).unwrap();
            // Not rendered: a graph may ask for a lot in earnest.
            let result = catch_unwind(|| Session::default().load(dir.0.join(name)).is_ok());
            assert!(result.is_ok(), "version {seed} panics");
        }
    }
}
