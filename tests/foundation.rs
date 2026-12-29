use matdesk::{Error, Field, Graph, Node::*, Noise as Generator};

#[test]
fn centered_and_wrapped() {
    let f = Field::new(3, 2, vec![0., 1., 2., 3., 4., 5.]).unwrap();
    assert_eq!(f.dimensions(), [3, 2]);
    assert_eq!(f.sample(0.5, 0.75), Ok(4.));
    assert_eq!(f.sample(0., 0.25), Ok(1.));
    assert_eq!(f.sample(0., 0.), Ok(2.5));
    assert_eq!(f.sample(-2.125, 4.625), f.sample(0.875, 0.625));
    assert_eq!(f.sample(f64::NAN, 0.), Err(Error::NonFinite));
    assert_eq!(Field::new(0, 1, vec![]), Err(Error::InvalidExtent));
    assert_eq!(
        Field::new(u32::MAX, u32::MAX, vec![]),
        Err(Error::InvalidExtent)
    );
    assert_eq!(Field::new(2, 2, vec![0.]), Err(Error::WrongLength));
    assert_eq!(Field::new(1, 1, vec![f32::INFINITY]), Err(Error::NonFinite));
}

#[test]
fn repeatable_noise() {
    let n = Generator::new(47, [5, 3]).unwrap();
    for (u, v) in [(0., 0.), (-0.001, 0.4), (0.88, 0.999)] {
        assert!((n.sample(u, v).unwrap() - n.sample(u + 3., v - 2.).unwrap()).abs() < 1e-6);
    }
    let f = n.render(17, 13).unwrap();
    assert_eq!(f, n.render(17, 13).unwrap());
    assert_ne!(
        f,
        Generator::new(48, [5, 3]).unwrap().render(17, 13).unwrap()
    );
    assert_eq!(f.pixels()[17], n.sample(0.5 / 17., 1.5 / 13.).unwrap());
    assert!(f.pixels().iter().all(|x| (0.0..=1.0).contains(x)));
    assert!(Generator::new(1, [0, 3]).is_err());
    assert!(n.render(3, 0).is_err());
}

#[test]
fn bad_graphs() {
    let mut g = Graph::default();
    assert!(g.insert(" ", Constant(0.)).is_err());
    assert!(g.insert("x", Constant(f32::NAN)).is_err());
    assert!(g.insert("x", Add("x".into(), "x".into())).is_err());
    g.insert("x", Constant(1.)).unwrap();
    assert!(g.insert("x", Constant(0.)).is_err());
    assert!(
        g.insert("y", Multiply("x".into(), "missing".into()))
            .is_err()
    );
    for max in [-1., f32::NAN, f32::INFINITY] {
        assert!(
            g.insert(
                "y",
                Clamp {
                    input: "x".into(),
                    min: 0.,
                    max
                }
            )
            .is_err()
        );
    }
    assert!(g.evaluate(&["x", "y"], 1, 1).is_err());
    assert!(g.evaluate(&[], 1, 1).is_err());
}

#[test]
fn shared_branches_once_and_no_unrelated_work() {
    let mut g = Graph::default();
    g.insert("n", Noise(Generator::new(47, [2, 3]).unwrap()))
        .unwrap();
    g.insert("bias", Constant(0.5)).unwrap();
    g.insert("big", Constant(f32::MAX)).unwrap();
    g.insert("overflow", Add("big".into(), "big".into()))
        .unwrap();
    g.insert("a", Add("n".into(), "bias".into())).unwrap();
    g.insert("b", Multiply("n".into(), "bias".into())).unwrap();
    g.insert(
        "c",
        Clamp {
            input: "a".into(),
            min: 0.,
            max: 1.,
        },
    )
    .unwrap();
    let run = g.evaluate(&["b", "c", "b"], 7, 5).unwrap();
    assert_eq!(run.evaluated(), ["n", "bias", "a", "b", "c"]);
    assert!(run.get("overflow").is_none());
    for (i, x) in run.get("n").unwrap().pixels().iter().enumerate() {
        assert_eq!(run.get("b").unwrap().pixels()[i], x * 0.5);
        assert_eq!(run.get("c").unwrap().pixels()[i], (x + 0.5).min(1.));
    }
    assert_eq!(
        g.evaluate(&["overflow"], 1, 1).unwrap_err().root(),
        &Error::NonFinite
    );
}
