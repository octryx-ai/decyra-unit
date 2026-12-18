//! Compare case digests across builds without writing inputs or outputs to disk.
use decyra_unit::Unit;
use serde_json::Value;
use sha2::{Digest, Sha256};

fn main() -> Result<(), String> {
    let dir = std::env::args_os()
        .nth(1)
        .ok_or("missing source directory")?;
    let root = std::path::Path::new(&dir);
    let (unit, cases) = Unit::for_check(root)?;
    if cases.is_empty() {
        return Err("no saved cases".into());
    }
    let mut expected = 0;
    let mut outputs = Sha256::new();
    let mut full = Sha256::new();
    let mut fields = 0;
    for case in &cases {
        let (event, now) = inputs(case);
        let mut value = unit.run_stream(event, event, now)?;
        let mut record = unit.full_record(event, event, now)?;
        expected += verify(&value, &case["expect"]["values"])?;
        fields += record.as_object().ok_or("missing full record")?.len();
        value.sort_all_objects();
        record.sort_all_objects();
        outputs.update(value.to_string());
        full.update(record.to_string());
    }
    println!(
        "{} cases, {expected} expectations matched, {fields} full-record fields",
        cases.len()
    );
    println!("Stream {:02x?}", outputs.finalize());
    println!("Full {:02x?}", full.finalize());
    if std::env::args_os().nth(2).is_some_and(|a| a == "--bench") {
        measure("stream", &cases, |e, t| unit.run_stream(e, e, t))?;
        measure("full", &cases, |e, t| unit.full_record(e, e, t))?;
    }
    Ok(())
}
fn verify(value: &Value, expected: &Value) -> Result<usize, String> {
    let mut count = 0;
    for group in expected.as_object().ok_or("missing expectations")?.values() {
        for (key, want) in group.as_object().ok_or("invalid expectation")? {
            if value.get(key) != Some(want) {
                return Err("case output mismatch".into());
            }
            count += 1;
        }
    }
    if count == 0 {
        return Err("empty case".into());
    }
    Ok(count)
}

fn inputs(case: &Value) -> (&Value, i64) {
    let event = if case["given"]["stream"].is_null() {
        &case["request"]["payload"]
    } else {
        &case["given"]["stream"]
    };
    let now = case["request"]["at"].as_i64().unwrap_or(1_796_774_400_000);
    (event, now)
}

fn measure(
    label: &str,
    cases: &[Value],
    run: impl Fn(&Value, i64) -> Result<Value, String>,
) -> Result<(), String> {
    let mut samples = Vec::new();
    for round in 0..105 {
        for case in cases {
            let (event, now) = inputs(case);
            let start = std::time::Instant::now();
            std::hint::black_box(run(event, now)?);
            if round >= 5 {
                samples.push(start.elapsed().as_secs_f64() * 1e6);
            }
        }
    }
    samples.sort_unstable_by(f64::total_cmp);
    let n = samples.len();
    println!(
        "{label} n={n} p50={:.1}us p95={:.1}us",
        samples[n / 2 - 1],
        samples[n / 20 * 19 - 1]
    );
    Ok(())
}
