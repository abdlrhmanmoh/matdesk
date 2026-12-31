//! Finished pictures are the same on every computer, as maps are.
use std::{path::PathBuf, process::Command};

fn hash(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}
fn shoot(graph: &str, settings: &[&str], threads: &str, plain: bool) -> Vec<u8> {
    let name = format!(
        "matdesk-final-{}-{threads}-{plain}-{graph}.png",
        std::process::id()
    );
    let out: PathBuf = std::env::temp_dir().join(name.replace('/', "-"));
    let mut command = Command::new(env!("CARGO_BIN_EXE_matdesk"));
    command
        .args([&format!("examples/{graph}.matdesk"), "--final", "60", "40"])
        .arg(&out)
        .args(["samples=6", "maps=128", "--threads", threads])
        .args(settings);
    if plain {
        command.env("MATDESK_PLAIN", "1");
    }
    let run = command.output().unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let file = std::io::BufReader::new(std::fs::File::open(&out).unwrap());
    let mut reader = png::Decoder::new(file).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut data).unwrap();
    std::fs::remove_file(out).unwrap();
    assert_eq!(data.len(), 3 * 60 * 40);
    data
}

/// Change these only with the renderer itself, never because another computer differs.
#[test]
fn a_finished_picture_has_the_same_bytes_everywhere() {
    for (graph, settings, expected) in [
        (
            "models/crate",
            &["fstop=2", "sky=day"][..],
            0x8c2d_8203_1fb9_4ccb_u64,
        ),
        (
            "star_glass",
            &["shape=wall", "sky=overcast"],
            0xdc4b_e630_045f_3759,
        ),
        ("weathered_steel", &[], 0x6188_8507_b07b_6230),
    ] {
        let one = shoot(graph, settings, "1", true);
        assert!(one == shoot(graph, settings, "7", false), "{graph}");
        assert_eq!(hash(&one), expected, "{graph}: {:#018x}", hash(&one));
    }
}
#[test]
fn mistakes_are_named() {
    for (settings, said) in [
        (&["fov=3"][..], "no setting fov"),
        (&["lens"], "NAME=VALUE"),
        (&["sky=none", "lamps=off"], "no light"),
        (&["frame=Lid"], "parts of a model"),
        (&["maps=nowhere"], "no base_color.png"),
        (&["sky=missing.hdr"], "missing.hdr"),
    ] {
        let run = Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .args(["examples/oak_floor.matdesk", "--final", "16", "16"])
            .arg(std::env::temp_dir().join("matdesk-never.png"))
            .args(settings)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&run.stderr).into_owned();
        assert!(
            !run.status.success() && text.contains(said),
            "{settings:?}: {text}"
        );
    }
}
