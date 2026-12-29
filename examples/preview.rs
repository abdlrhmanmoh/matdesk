use matdesk::{Graph, Node, Noise};
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut graph = Graph::default();
    graph.insert("base", Node::Noise(Noise::new(47, [8, 5])?))?;
    graph.insert("detail", Node::Noise(Noise::new(48, [32, 20])?))?;
    graph.insert("weight", Node::Constant(0.2))?;
    graph.insert("grain", Node::Multiply("detail".into(), "weight".into()))?;
    graph.insert("sum", Node::Add("base".into(), "grain".into()))?;
    graph.insert(
        "preview",
        Node::Clamp {
            input: "sum".into(),
            min: 0.,
            max: 1.,
        },
    )?;
    let run = graph.evaluate(&["preview"], 320, 200)?;
    let field = run.get("preview").unwrap();
    let [w, h] = field.dimensions();
    let mut file = std::fs::File::create("preview.pgm")?;
    write!(file, "P5\n{w} {h}\n255\n")?;
    let bytes: Vec<_> = field
        .pixels()
        .iter()
        .map(|x| (x * 255.).round() as u8)
        .collect();
    file.write_all(&bytes)?;
    Ok(())
}
