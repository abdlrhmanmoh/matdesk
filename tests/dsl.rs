use matdesk::Session;
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

fn equivalent(original: &str, edit: &str) {
    let mut s = Session::default();
    s.apply(original).unwrap();
    let count = s.evaluate(&["z"], 31, 17).unwrap().evaluated_count();
    s.apply(edit).unwrap();
    let run = s.evaluate(&["z"], 31, 17).unwrap();
    assert_eq!(run.evaluated_count(), 0, "{edit}");
    assert_eq!(run.hits(), count);
}

#[test]
fn canonical_named_lowering_and_defaults() {
    equivalent(
        "z=blend_mode(rotate(noise(18446744073709551615,4,4),25,.5,.5,1),gradient(),.4,3)",
        "z=blend_mode(mode=overlay, mask=.4, b=gradient(),\n a=rotate(resample=nearest, degrees=25,\n input=noise(x=4,seed=18446744073709551615)))",
    );
    equivalent(
        "z=slope_blur(gradient(),noise(1,3),.02,4,min)",
        "z=gradient() # ) ;\n # skip\n |> slope_blur(mode=min, samples=4,\n guide=noise(seed=1,3),radius=.02)",
    );
    equivalent(
        "z=tile(gradient(),2,3,0,.1,2)",
        "z=gradient() | tile(2,3,resample=bicubic,offset_y=.1)",
    );
    equivalent(
        "z=rotate(gradient(),20)",
        "z=rotate(degrees=20,input=gradient(),resample=bilinear)",
    );
    equivalent(
        "z=gradient_stops(gradient(),0,rgb(0,0,0),1,rgb(1,0,0))",
        "z=gradient() | gradient_stops(color=rgb(b=0,g=0,r=0),position=0,position=1,color=rgb(1,0,0))",
    );
    equivalent(
        "z=splatter(scatter_layout(1,2,.1,.2,0),0,1,1,.4,.3)",
        "z=splatter(background=0,layout=scatter_layout(1,2,.1,.2,0),mask=1,pattern=1,pattern=.4,mask=.3)",
    );
}

#[test]
fn aliases_follow_numeric_modes() {
    for (i, mode) in "normal multiply screen overlay darken lighten add subtract difference exclusion soft_light hard_light".split_whitespace().enumerate() {
        equivalent(&format!("z=blend_mode(.2,.8,1,{i})"), &format!("z=blend_mode(.2,.8,1,{mode})"));
    }
}

#[test]
fn bad_bindings_are_atomic_and_located() {
    let mut s = Session::default();
    s.apply("z=noise(1,4)").unwrap();
    s.evaluate(&["z"], 31, 17).unwrap();
    for (bad, reason) in [
        ("noise(1,seed=2,x=3)", "duplicate"),
        ("noise(y=2,1,3)", "ambiguous"),
        ("noise(x=2)", "missing"),
        ("blur(1,amount=.1)", "unknown"),
        ("1 | rotate(input=1,degrees=30)", "duplicate"),
        ("rotate(1,30,cy=.3,cy=.4)", "duplicate"),
        ("rotate(1,resample=nearest)", "missing"),
        ("rotate(1,30,resample=linear)", "unknown"),
        ("blend_mode(1,0,1,mode=over)", "unknown"),
        ("path(0,0,x=0,x=1)", "duplicate"),
        ("path(0,0,0,0,1)", "missing"),
        ("1; | invert()", "expected"),
        ("add(1,2 3)", "unexpected"),
    ] {
        let err = s.apply(&format!("z=0; q={bad}")).unwrap_err().to_string();
        assert!(err.contains(reason), "{bad}: {err}");
        assert_eq!(s.evaluate(&["z"], 31, 17).unwrap().evaluated_count(), 0);
    }
    let err = s
        .apply("z=1\n | rotate(\n degrees=30, # test\n\n resample=wrong\n )")
        .unwrap_err()
        .to_string();
    assert!(err.contains("line 5:"), "{err}");
}

#[test]
fn nested_files_and_stdin() {
    let dir = std::env::temp_dir().join(format!("matdesk-dsl-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("a#;(b).matdesk"),
        "graph Pair(\n a:gray,b:gray)\nout v=add(\n b=b, a=a)\n | invert()",
    )
    .unwrap();
    let import = "import \"a#;(b).matdesk\"; # ignore ; (\n";
    let body =
        "z=@Pair(\n b=gradient(),\n a=noise(1,\n 4))\n |> rotate(30,\n resample=nearest); extra=1";
    fs::write(dir.join("root.matdesk"), format!("{import}{body}")).unwrap();
    let mut s = Session::default();
    s.load(dir.join("root.matdesk")).unwrap();
    s.evaluate(&["z"], 31, 17).unwrap();
    s.apply("z=@Pair(a=noise(1,4),b=gradient()) | rotate(30,.5,.5,1)")
        .unwrap();
    assert_eq!(s.evaluate(&["z"], 31, 17).unwrap().evaluated_count(), 0);
    let mut child = Command::new(env!("CARGO_BIN_EXE_matdesk"))
        .current_dir(&dir)
        .args(["-", "z", "31", "17", "z.png"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(body.replace("@Pair", "add").as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success());
    assert!(dir.join("z.png").is_file());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn numbers_can_be_calculated() {
    let mut s = Session::default();
    s.replace_inline(
        "graph G(seed: int = 18446744073709551614, w: number 0..1 = .2)
        a = fractal($seed+1,2*3-(1+1)); b = fractal(18446744073709551615,4)
        c = smoothstep(a,.5-$w*.5,(.5+$w/2)); d = smoothstep(a,.4,.6)
        t = @Tiles(columns=2*3,rows=6,joint=$w/4); v = @Tiles(columns=6,rows=6,joint=.05)
        out x = abs(a-b)+abs(c-d)+abs(t.edge-v.edge)",
        &[],
    )
    .unwrap();
    let run = s.evaluate(&["x"], 32, 32).unwrap();
    assert!(run.get("x").unwrap().pixels().iter().all(|x| *x < 1e-6));
    let mut s = Session::default();
    for (bad, why) in [
        ("smoothstep(u(),v(),1)", "no field can stand here"),
        ("fractal(1,2-3)", "negative"),
        ("fractal(1,4/2)", "not /"),
        ("smoothstep(u(),0,1/0)", "no finite result"),
        ("smoothstep(u(),0,(1+1)", "expected )"),
        ("@Tiles(columns=100*9)", "expected integer 1..=256"),
    ] {
        let e = s.apply(&format!("x={bad}")).unwrap_err().to_string();
        assert!(e.contains(why), "{bad}: {e}");
    }
}

#[test]
fn text_from_editors_on_windows() {
    let plain = "matdesk 1\n# note\na = u()\nb = a*2\n";
    let marked = format!("\u{feff}{}", plain.replace('\n', "\r\n"));
    let pixels = |source: &str| {
        let mut s = Session::default();
        s.apply(source).unwrap();
        let run = s.evaluate(&["b"], 8, 8).unwrap();
        run.get("b").unwrap().pixels().to_vec()
    };
    assert_eq!(pixels(plain), pixels(&marked));
}
