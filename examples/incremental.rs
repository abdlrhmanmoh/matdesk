use matdesk::{Error, Session};
fn main() -> Result<(), Error> {
    let mut session = Session::default();
    for patch in [
        "grain=noise(seed=47,x=8,y=5); gain=.6; mask=grain*gain+.2 | clamp(0,1)",
        "",
        "gain=.8",
    ] {
        session.apply(patch)?;
        let r = session.evaluate(&["mask"], 320, 200)?;
        println!(
            "mask[0]={:.5} hits={} evaluated={} {:?}",
            r.get("mask").unwrap().pixels()[0],
            r.hits(),
            r.evaluated_count(),
            r.evaluated()
        );
    }
    Ok(())
}
