use matdesk::{Error, Field, Session};

#[test]
fn constants_and_what_follows_from_them_hold_one_value() {
    let mut s = Session::default();
    s.apply(
        "u=.3; v=u*2-.1; c=rgb(.2,-0,.7); n=normal(v,.4); k=gradient_map(v,c,c)
         t=rotate(k,33,resample=bicubic); d=distance(u,.2); z=-0*u; g=gradient()
         mixed=g*u; soft=blur(v,.02)",
    )
    .unwrap();
    let uniform = ["u", "v", "c", "n", "k", "t", "d", "z", "soft"];
    s.evaluate(&uniform, 640, 410).unwrap();
    assert!(s.cache_bytes() < 16 * 1024, "{}", s.cache_bytes());
    let run = s.evaluate(&["v", "z", "t", "n", "mixed"], 5, 3).unwrap();
    let v = run.get("v").unwrap();
    assert_eq!(v.pixels().uniform(), Some(0.3_f32 * 2. - 0.1));
    assert_eq!((v.dimensions(), v.pixels().len()), ([5, 3], 15));
    assert_eq!(v.sample(0.13, -4.4), Ok(v.pixels()[14]));
    let z = run.get("z").unwrap().pixels();
    assert!(z.iter().all(|x| x.to_bits() == (-0_f32).to_bits()));
    assert_eq!(run.color("t").unwrap().pixels(), [[0.2, 0., 0.7]; 15]);
    assert_eq!(run.normal("n").unwrap().pixels(), [[0., 0., 1.]; 15]);
    let mixed = run.get("mixed").unwrap().pixels();
    assert_eq!(mixed.uniform(), None);
    for (m, g) in mixed.iter().zip(run.get("g").unwrap().pixels().iter()) {
        assert_eq!(*m, g * 0.3);
    }
}

#[test]
fn views_compare_and_read_like_planes() {
    let dense = Field::new(3, 2, vec![0.5; 6]).unwrap();
    let uniform = Field::constant(3, 2, 0.5).unwrap();
    assert_eq!(dense, uniform);
    assert_ne!(uniform, Field::constant(2, 3, 0.5).unwrap());
    assert_eq!(uniform.pixels().to_vec(), vec![0.5; 6]);
    assert_eq!(uniform.pixels().iter().rev().count(), 6);
    assert_eq!(uniform.pixels().get(5), Some(&0.5));
    assert_eq!(uniform.pixels().get(6), None);
    assert_ne!(uniform.pixels(), [0.5; 5]);
    assert_eq!(Field::constant(0, 2, 0.5), Err(Error::InvalidExtent));
    assert_eq!(
        Field::constant(u32::MAX, u32::MAX, 0.5),
        Err(Error::InvalidExtent)
    );
    assert_eq!(Field::constant(1, 2, f32::NAN), Err(Error::NonFinite));
}

#[test]
fn uniform_overflow_still_fails() {
    let mut s = Session::default();
    s.apply("a=3e38; b=a*a").unwrap();
    let error = s.evaluate(&["b"], 640, 410).unwrap_err();
    assert_eq!(error.root(), &Error::NonFinite);
}
