//! Changes of whole colors and colors taken from another field.
use matdesk::{Session, linear_to_srgb};

fn colors(source: &str) -> Vec<[f32; 3]> {
    let mut s = Session::default();
    s.apply(source).unwrap();
    let run = s.evaluate(&["x"], 64, 48).unwrap();
    run.color("x").unwrap().pixels().to_vec()
}
fn mean(pixels: &[[f32; 3]]) -> [f32; 3] {
    std::array::from_fn(|c| pixels.iter().map(|p| p[c]).sum::<f32>() / pixels.len() as f32)
}
const BASE: &str = "c=gradient_map(fractal(3,4),srgb(70,50,40),srgb(200,150,110))";

#[test]
fn neutral_settings_change_nothing_and_each_control_does_its_own() {
    let base = colors(&format!("{BASE}\nx=c"));
    let same = colors(&format!("{BASE}\nx=color_adjust(c)"));
    for (a, b) in base.iter().zip(&same) {
        assert!((0..3).all(|c| (a[c] - b[c]).abs() < 2e-3), "{a:?} {b:?}");
    }
    let gray = colors(&format!("{BASE}\nx=color_adjust(c,saturation=0)"));
    assert!(gray.iter().all(|p| (p[0] - p[2]).abs() < 2e-3));
    let [r, _, b] = mean(&base);
    let cold = mean(&colors(&format!(
        "{BASE}\nx=color_adjust(c,temperature=-1)"
    )));
    assert!(cold[2] / cold[0] > 1.3 * b / r);
    let blue = mean(&colors(&format!("{BASE}\nx=color_adjust(c,hue=180)")));
    assert!(blue[2] > blue[0]);
    // A map steers it from place to place, and colors stay ones that a screen shows.
    let wild = colors(&format!(
        "{BASE}\nx=color_adjust(c,hue=u()*360,saturation=6,contrast=4,lightness=v()-.5)"
    ));
    assert!(wild.as_flattened().iter().all(|v| (0. ..=1.).contains(v)));
}

#[test]
fn matched_colors_follow_the_order_and_the_shares() {
    // Three tenths dark red, the rest light green, whatever the input looks like.
    let to = "to=gradient_map(smoothstep(u(),.3,.3),srgb(90,20,10),srgb(170,210,150))";
    for input in [
        "fractal(9,5)",
        "gradient_map(fractal(9,5)*.1,rgb(0,0,.2),rgb(1,1,1))",
    ] {
        let found = colors(&format!("{to}\nx=match_color({input},to)"));
        let red = found.iter().filter(|p| p[0] > p[1]).count() as f64 / found.len() as f64;
        assert!((red - 0.3).abs() < 0.02, "{red}");
    }
    let half = colors(&format!("{to}\nx=match_color(rgb(1,1,1),to,0)"));
    assert!(half.iter().all(|p| p[0] == 1.));
}

#[test]
fn equalize_gives_every_value_the_same_share() {
    let mut s = Session::default();
    s.apply("x=equalize(power(fractal(5,6),3))").unwrap();
    let run = s.evaluate(&["x"], 128, 128).unwrap();
    let field = run.get("x").unwrap().pixels();
    for cut in [0.1, 0.3, 0.8] {
        let below = field.iter().filter(|v| **v < cut).count() as f32 / field.len() as f32;
        assert!((below - cut).abs() < 0.01, "{cut}: {below}");
    }
}

#[test]
fn a_palette_goes_back_into_a_graph() {
    let photo = colors(&format!("{BASE}\nx=c"));
    let rgb: Vec<u8> = photo
        .as_flattened()
        .iter()
        .map(|v| (linear_to_srgb(*v) * 255.).round() as u8)
        .collect();
    let palette = matdesk::palette(&rgb, 6);
    assert_eq!(palette.len(), 6);
    assert!((palette.iter().map(|(_, share)| share).sum::<f64>() - 1.).abs() < 1e-9);
    assert!(palette.is_sorted_by_key(|(c, _)| c.map(u32::from).iter().sum::<u32>()));
}
