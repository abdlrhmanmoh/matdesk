//! Noise and cells without lattice alignment.
use matdesk::Session;

fn plane(source: &str, w: u32, h: u32) -> Vec<f32> {
    let mut s = Session::default();
    s.apply(&format!("z={source}")).unwrap();
    let run = s.evaluate(&["z"], w, h).unwrap();
    run.get("z").unwrap().pixels().to_vec()
}

fn mean(values: impl Iterator<Item = f64> + Clone) -> f64 {
    values.clone().sum::<f64>() / values.count() as f64
}

const ALL: [&str; 6] = [
    "fractal(5,4,7)",
    "fractal(5,4,7,style=billow)",
    "fractal(5,4,7,style=ridged)",
    "voronoi(5,4,7)",
    "voronoi(5,4,7,output=second)",
    "voronoi(5,4,7,output=smooth)",
];

/// A step across either seam is no larger than the steps inside the tile.
#[test]
fn continuous_across_both_seams_on_a_rectangle() {
    let (w, h) = (192, 128);
    for source in ALL {
        let p = plane(source, w, h);
        let at = |x: u32, y: u32| f64::from(p[(y % h * w + x % w) as usize]);
        let across = |x: u32| {
            mean(
                (0..h)
                    .map(move |y| (y, x))
                    .map(|(y, x)| (at(x, y) - at(x + 1, y)).abs()),
            )
        };
        let down = |y: u32| {
            mean(
                (0..w)
                    .map(move |x| (x, y))
                    .map(|(x, y)| (at(x, y) - at(x, y + 1)).abs()),
            )
        };
        let widest = (0..w - 1).map(across).fold(0., f64::max);
        let tallest = (0..h - 1).map(down).fold(0., f64::max);
        assert!(across(w - 1) <= widest * 1.05, "{source}");
        assert!(down(h - 1) <= tallest * 1.05, "{source}");
    }
}

/// Neighbors along the axes differ about as much as neighbors along the diagonals.
#[test]
fn fractal_has_no_preferred_axis() {
    let n = 256;
    let step = |dx: usize, dy: usize, seed: u64| {
        let p = plane(&format!("fractal({seed},8,octaves=1)"), n as u32, n as u32);
        mean(
            (0..n * n)
                .map(move |i| {
                    let j = (i / n + dy) % n * n + (i % n + dx) % n;
                    f64::from(p[i] - p[j]).powi(2)
                })
                .collect::<Vec<_>>()
                .into_iter(),
        )
    };
    let axis: f64 = (1..5).map(|s| step(10, 0, s) + step(0, 10, s)).sum();
    let diagonal: f64 = (1..5).map(|s| step(7, 7, s) + step(7, n - 7, s)).sum();
    assert!(
        (0.8..1.25).contains(&(axis / diagonal)),
        "{}",
        axis / diagonal
    );
}

#[test]
fn fractal_keeps_its_tone_for_any_detail_and_size() {
    for source in [
        "octaves=1",
        "octaves=5",
        "octaves=9,roughness=.7",
        "octaves=16,roughness=.3",
    ] {
        for size in [64, 256] {
            let p = plane(
                &format!("fractal(3,12,{source})").replace("(3,12,", "(3,12,12,"),
                size,
                size,
            );
            let center = mean(p.iter().map(|&x| f64::from(x)));
            let spread = mean(p.iter().map(|&x| (f64::from(x) - center).powi(2))).sqrt();
            assert!((center - 0.5).abs() < 0.05, "{source} {center}");
            assert!(
                (0.1..0.22).contains(&spread),
                "{source} at {size}: {spread}"
            );
        }
    }
}

/// The same picture at every size, not a new one.
#[test]
fn larger_renders_refine_smaller_ones() {
    for source in ALL {
        let (small, large) = (plane(source, 128, 128), plane(source, 256, 256));
        let error = mean((0..128 * 128).map(|i| {
            let j = (i / 128 * 2) * 256 + i % 128 * 2;
            let sum = large[j] + large[j + 1] + large[j + 256] + large[j + 257];
            f64::from(small[i] - sum / 4.).abs()
        }));
        assert!(error < 0.03, "{source} {error}");
    }
}

#[test]
fn voronoi_outputs_describe_the_same_cells() {
    let get = |output: &str| plane(&format!("voronoi(8,6,5,output={output})"), 211, 173);
    let [near, second, gap, smooth, shade] = ["near", "second", "gap", "smooth", "shade"].map(get);
    let mut shades: Vec<_> = shade.iter().map(|x| x.to_bits()).collect();
    for i in 0..near.len() {
        assert!(near[i] <= second[i] && smooth[i] <= near[i] + 1e-6);
        assert!((second[i] - near[i] - gap[i]).abs() < 1e-5);
        // Inside a cell the shade cannot change.
        if i % 211 > 0 && gap[i].min(gap[i - 1]) > 0.1 {
            assert_eq!(shade[i], shade[i - 1]);
        }
    }
    shades.sort_unstable();
    shades.dedup();
    assert!((24..=30).contains(&shades.len()), "{}", shades.len());
    assert!(shade.iter().all(|x| (0. ..1.).contains(x)));
}
