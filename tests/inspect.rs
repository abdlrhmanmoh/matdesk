use std::{fs, process::Command};
#[test]
fn view_cli() {
    let path = std::env::temp_dir().join(format!("matdesk-view-{}.png", std::process::id()));
    let run = |view: &str, extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .args(["examples/cobblestone.matdesk", "--view", view, "48"])
            .arg(&path)
            .args(extra)
            .output()
            .unwrap()
    };
    for (name, extra, side) in [("plane", &["0", "-45", "1"][..], 48), ("quad", &[][..], 96)] {
        let output = run(name, extra);
        assert!(
            output.status.success(),
            "{:?}",
            String::from_utf8_lossy(&output.stderr)
        );
        let reader = png::Decoder::new(std::io::Cursor::new(fs::read(&path).unwrap()))
            .read_info()
            .unwrap();
        assert_eq!(reader.info().size(), (side, side));
        assert_eq!(reader.info().color_type, png::ColorType::Rgb);
        fs::remove_file(&path).unwrap();
    }
    for (name, extra) in [
        ("unknown", &[][..]),
        ("quad", &["1", "2", "3"][..]),
        ("sphere", &["0", "NaN", "1"][..]),
    ] {
        assert!(!run(name, extra).status.success());
        assert!(!path.exists());
    }
}
