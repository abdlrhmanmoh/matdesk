//! Several pictures side by side with a caption under each, to compare them.
use crate::{
    export::{Format, Image},
    label,
};

/// Lay out opaque color pictures in rows of `columns`. Smaller ones sit in the middle of
/// their place.
pub fn sheet(pictures: &[(String, Image)], columns: usize) -> Image {
    const GAP: usize = 6;
    const TEXT: usize = label::CELL[1] + 4;
    let size = |axis: usize| {
        let sizes = pictures.iter().map(|(_, p)| p.dimensions[axis] as usize);
        sizes.max().unwrap_or(0)
    };
    let [w, h] = [size(0), size(1)];
    let columns = columns.max(1);
    let width = GAP + columns * (w + GAP);
    let height = GAP + pictures.len().div_ceil(columns) * (h + TEXT + GAP);
    let mut rgb = [28, 28, 30].repeat(width * height);
    for (i, (caption, image)) in pictures.iter().enumerate() {
        assert_eq!(image.format, Format::Rgb8, "a sheet takes color pictures");
        let [x, y] = [
            GAP + i % columns * (w + GAP),
            GAP + i / columns * (h + TEXT + GAP),
        ];
        let [across, down] = image.dimensions.map(|n| n as usize);
        let [left, top] = [x + (w - across) / 2, y + (h - down) / 2];
        for (row, line) in image.bytes.chunks_exact(3 * across).enumerate() {
            rgb[3 * ((top + row) * width + left)..][..line.len()].copy_from_slice(line);
        }
        let caption: String = caption.chars().take(w / label::CELL[0]).collect();
        label::draw(&mut rgb, width, [x, y + h + 4], &caption, [225; 3]);
    }
    Image {
        dimensions: [width as u32, height as u32],
        format: Format::Rgb8,
        bytes: rgb,
    }
}

#[test]
fn pictures_of_different_sizes_share_one_grid() {
    let plain = |w: u32, h: u32| Image {
        dimensions: [w, h],
        format: Format::Rgb8,
        bytes: vec![200; (3 * w * h) as usize],
    };
    let cells = [(40, 40), (40, 20), (20, 40)].map(|(w, h)| ("a=1".to_owned(), plain(w, h)));
    let image = sheet(&cells, 2);
    assert_eq!(image.dimensions, [98, 6 + 2 * (40 + 14 + 6)]);
    let filled = image.bytes.iter().filter(|b| **b == 200).count();
    assert_eq!(filled, 3 * (40 * 40 + 40 * 20 + 20 * 40));
}
