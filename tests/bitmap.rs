use matdesk::{
    Bitmap,
    BitmapFilter::{Bicubic, Bilinear, Nearest},
    Session, srgb_to_linear,
};
use std::{fs, io::Cursor, process::Command};

#[test]
fn input_snapshots_resample_across_the_seam_and_replace_atomically() {
    let mut s = Session::default();
    s.apply("graph Photo(src:gray); out value=src; out reverse=1-src")
        .unwrap();
    assert!(s.evaluate(&["value"], 4, 3).is_err());
    let bitmap = |filter| Bitmap::gray8(2, 1, &[0, 255], filter).unwrap();
    s.bind_bitmap("src", bitmap(Bilinear)).unwrap();
    let r = s.evaluate(&["value", "reverse"], 4, 3).unwrap();
    assert_eq!(
        r.get("value").unwrap().pixels(),
        [0.25, 0.25, 0.75, 0.75].repeat(3)
    );
    s.bind_bitmap("src", bitmap(Bilinear)).unwrap();
    assert_eq!(s.evaluate(&["reverse"], 4, 3).unwrap().evaluated_count(), 0);
    assert!(
        s.bind_bitmap(
            "src",
            Bitmap::rgb8(1, 1, &[1, 2, 3], false, Nearest).unwrap()
        )
        .is_err()
    );
    assert!(s.bind_bitmap("other", bitmap(Nearest)).is_err());
    assert!(s.apply("src=1").is_err());
    assert_eq!(s.evaluate(&["reverse"], 4, 3).unwrap().evaluated_count(), 0);
    s.bind_bitmap("src", bitmap(Nearest)).unwrap();
    assert_eq!(
        s.evaluate(&["value"], 4, 3)
            .unwrap()
            .get("value")
            .unwrap()
            .pixels(),
        [0., 0., 1., 1.].repeat(3)
    );
    s.bind_bitmap("src", Bitmap::gray8(2, 1, &[255, 0], Nearest).unwrap())
        .unwrap();
    assert_eq!(
        s.evaluate(&["value"], 4, 3)
            .unwrap()
            .get("value")
            .unwrap()
            .pixels(),
        [1., 1., 0., 0.].repeat(3)
    );
    s.bind_bitmap("src", bitmap(Bicubic)).unwrap();
    let r = s.evaluate(&["value"], 4, 1).unwrap();
    assert_eq!(
        r.get("value").unwrap().pixels(),
        [0.15625, 0.15625, 0.84375, 0.84375]
    );
}

#[test]
fn transfer_is_explicit_and_happens_before_interpolation() {
    let mut s = Session::default();
    s.apply("graph Photo(src:color); out value=channel(src,green)")
        .unwrap();
    let bytes = [0, 128, 255, 0, 0, 0];
    for srgb in [false, true] {
        s.bind_bitmap("src", Bitmap::rgb8(2, 1, &bytes, srgb, Bilinear).unwrap())
            .unwrap();
        let x = 128. / 255.;
        let expected = if srgb { srgb_to_linear(x) } else { x };
        assert_eq!(
            s.evaluate(&["value"], 2, 1)
                .unwrap()
                .get("value")
                .unwrap()
                .pixels()[0],
            expected
        );
        assert_eq!(
            s.evaluate(&["value"], 1, 1)
                .unwrap()
                .get("value")
                .unwrap()
                .pixels()[0],
            expected * 0.5
        );
    }
    assert!(Bitmap::gray8(2, 1, &[1], Nearest).is_err());
    assert!(Bitmap::rgb8(2, 1, &[1, 2, 3], true, Nearest).is_err());
    assert!(Bitmap::gray16(0, 0, &[], Nearest).is_err());
}

#[test]
fn cli_imports_gray16_and_writes_linear_rgb8_without_srgb_transfer() {
    let dir = std::env::temp_dir().join(format!("matdesk-bitmap-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("height.png");
    let file = dir.join("test.matdesk");
    let output = dir.join("packed.png");
    fs::write(&file, "graph Pack(h:gray); out data=rgb_channels(h,.5,1-h)").unwrap();
    let mut encoder = png::Encoder::new(fs::File::create(&input).unwrap(), 2, 1);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Sixteen);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&[0x40, 0, 0xc0, 0])
        .unwrap();
    let call = |mode: &str| {
        Command::new(env!("CARGO_BIN_EXE_matdesk"))
            .args(["--bitmap", "h", mode, "nearest"])
            .arg(&input)
            .arg(&file)
            .args(["--data", "data", "2", "1"])
            .arg(&output)
            .output()
            .unwrap()
    };
    let result = call("gray");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let mut reader = png::Decoder::new(Cursor::new(fs::read(&output).unwrap()))
        .read_info()
        .unwrap();
    let mut pixels = [0; 6];
    reader.next_frame(&mut pixels).unwrap();
    assert_eq!(pixels, [64, 128, 191, 191, 128, 64]);
    assert!(!call("srgb").status.success());
    fs::write(&input, b"invalid").unwrap();
    assert!(!call("gray").status.success());
    fs::remove_dir_all(dir).unwrap();
}
