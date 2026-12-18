//! Read one JSON request from stdin and execute a single native step.
use decyra_calc::native::Program;
use serde::Deserialize;
use serde_json::{Map, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    step: Value,
    event: Value,
    #[serde(default)]
    nodes: Map<String, Value>,
    now: i64,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let request: Request = serde_json::from_reader(std::io::stdin().lock())?;
    let program = Program::compile(&request.step)?;
    let result = program.run(&request.event, &request.nodes, request.now)?;
    println!("{result}");
    Ok(())
}
