//! Water over a height field.
use matdesk::Session;

/// The three masks at 256 by 256.
fn run(source: &str) -> Vec<[f32; 3]> {
    let mut s = Session::default();
    s.apply(source).unwrap();
    let run = s.evaluate(&["x"], 256, 256).unwrap();
    run.color("x").unwrap().pixels().to_vec()
}
fn mean(map: &[[f32; 3]], channel: usize, keep: impl Fn(f64, f64) -> bool) -> f64 {
    let (mut sum, mut count) = (0., 0);
    for (i, texel) in map.iter().enumerate() {
        let [u, v] = [i % 256, i / 256].map(|n| (n as f64 + 0.5) / 256.);
        if keep(u, v) {
            sum += f64::from(texel[channel]);
            count += 1;
        }
    }
    sum / f64::from(count)
}

#[test]
fn water_goes_around_what_sticks_out() {
    // A round boss in the middle, and drops from a line above it.
    let boss = "h=1-smoothstep(circle(.5,.5,.12),-.02,.02)";
    let line = "s=(1-smoothstep(abs(v()-.25),.004,.006))*(1-smoothstep(abs(u()-.5),.1,.11))";
    // Some drops climb it, more with one seed than with another.
    let maps: Vec<_> = (1..5)
        .map(|seed| {
            run(&format!(
                "{boss}\n{line}\nx=runoff(h,.3,{seed},count=400,length=1,source=s)"
            ))
        })
        .collect();
    let map: Vec<_> = (0..256 * 256)
        .map(|i| std::array::from_fn(|c| maps.iter().map(|m| m[i][c]).sum::<f32>() / 4.))
        .collect();
    let inside = |u: f64, v: f64| (u - 0.5).hypot(v - 0.5) < 0.07;
    let beside = |u: f64, v: f64| (0.12..0.18).contains(&(u - 0.5).abs()) && (v - 0.5).abs() < 0.05;
    let above = |_: f64, v: f64| (0.05..0.2).contains(&v);
    assert!(mean(&map, 0, beside) > 3. * mean(&map, 0, inside));
    assert!(mean(&map, 0, above) < 0.5 * mean(&map, 0, beside));
    // Without the boss it falls straight through the middle.
    let map = run(&format!(
        "h=.5\n{line}\nx=runoff(h,.3,count=400,length=1,source=s)"
    ));
    assert!(mean(&map, 0, inside) > 4. * mean(&map, 0, beside));
}

#[test]
fn on_a_floor_it_stands_in_the_low_places() {
    let map = run("h=smoothstep(circle(.5,.5,.2),-.1,.1)\nx=runoff(h,.2,count=600,fall=0)");
    let low = |u: f64, v: f64| (u - 0.5).hypot(v - 0.5) < 0.1;
    let slope = |u: f64, v: f64| (0.16..0.24).contains(&(u - 0.5).hypot(v - 0.5));
    assert!(mean(&map, 1, low) > 3. * mean(&map, 1, slope));
}

#[test]
fn it_repeats_stays_in_range_and_needs_a_source() {
    let text = "h=fractal(3,6)\nx=runoff(h,.1,seed=4,count=300)";
    let map = run(text);
    assert_eq!(map, run(text));
    assert!(map.as_flattened().iter().all(|v| (0. ..=1.).contains(v)));
    let dry = run("h=fractal(3,6)\nx=runoff(h,.1,source=0)");
    assert!(dry.as_flattened().iter().all(|v| *v == 0.));
}

#[test]
fn drops_take_the_same_way_at_every_size() {
    let mut s = Session::default();
    s.apply("x=runoff(fractal(3,5,octaves=7),.2,1,300)")
        .unwrap();
    let mut at = |side: usize| {
        let run = s.evaluate(&["x"], side as u32, side as u32).unwrap();
        run.color("x").unwrap().pixels().to_vec()
    };
    let (small, large) = (at(200), at(600));
    let off = (0..200 * 200).filter(|i| {
        let [x, y] = [i % 200, i / 200].map(|n| n * 3 + 1);
        (small[*i][0] - large[y * 600 + x][0]).abs() > 0.02
    });
    assert_eq!(off.count(), 0);
}
