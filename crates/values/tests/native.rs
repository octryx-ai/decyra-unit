//! Native-only checks must also run without the compatibility engine.

use decyra_values::{
    DecyraValue as V,
    native::{Column, Matrix, Record, Round, ScalarType},
};
use serde_json::json;
use std::sync::Arc;

#[test]
fn json_keeps_types_and_missing_fields() {
    let event = json!({"z":null,"a":[true,1,1.0,"1",{},[]],"big":i64::MAX});
    let value = V::from(&event);
    let V::Record(fields) = &value else {
        panic!("record expected")
    };
    assert!(fields.get("missing").is_none());
    assert!(matches!(fields.get("z"), Some(V::Blank)));
    assert_eq!(value.to_json().to_string(), event.to_string());
    assert!(matches!(fields.get("big"), Some(V::Int(i64::MAX))));
    assert_eq!(V::Float(f64::INFINITY).to_json(), json!(null));
    assert_eq!(V::Float(f64::NAN).to_json(), json!(null));
    assert_eq!(V::Float(-0.0).to_json().to_string(), "-0.0");
}

#[test]
fn record_updates_do_not_leak_across_copies() {
    let mut a = Record::default();
    a.set("b", V::Int(1));
    a.set("a", V::Int(2));
    let mut b = a.clone();
    b.set("b", V::Blank);
    b.set("c", V::Int(3));
    assert!(matches!(a.get("b"), Some(V::Int(1))));
    assert!(a.get("c").is_none());
    assert_eq!(
        b.iter().map(|(n, _)| n).collect::<Vec<_>>(),
        ["b", "a", "c"]
    );
}

#[test]
fn loose_operations_distinguish_text_and_number_rules() {
    assert!(V::from("10").loose_lt(&V::from("2")));
    assert!(!V::from("10").loose_lt(&V::Int(2)));
    assert!(!V::from("01").loose_eq(&V::Int(1)));
    assert_eq!(V::from("2").loose_add(&V::from("3")).to_json(), json!("23"));
    assert_eq!(V::from("2").loose_add(&V::Int(3)).to_json(), json!(5.0));
    assert!(V::Float(f64::NAN).truth());
    assert!(!V::from("False").truth());
    assert!(V::from("FALSE").truth());
    assert_eq!(V::Float(1e16).text().as_ref(), "1e+16");
    assert_eq!(
        V::Float(544.184_387_207_031_3).text().as_ref(),
        "544.1843872070312"
    );
}

#[test]
fn rounding_and_category_names_precede_fallbacks() {
    let x = V::from(" -2.5 ");
    for (rule, want) in [
        (Round::HalfUp, -3.0_f64),
        (Round::HalfEven, -2.),
        (Round::Truncate, -2.),
    ] {
        assert_eq!(x.int_in(-5., 5., rule).to_bits(), want.to_bits());
    }
    let names: [Arc<str>; 3] = ["1", "two", "three"].map(Into::into);
    let get = |x: V| x.category(&names, &V::from("missing")).to_json();
    assert_eq!(get(V::from("1")), json!("1"));
    assert_eq!(get(V::Int(1)), json!("two"));
    assert_eq!(get(V::from("+1")), json!("missing"));
    assert_eq!(get(V::Float(f64::INFINITY)), json!("missing"));
}

fn columns() -> Vec<Column> {
    vec![
        Column::new(
            "rank",
            ScalarType::Int {
                min: -5.,
                max: 5.,
                round: Round::HalfEven,
            },
            None,
        ),
        Column::new("name", ScalarType::Text, Some(V::from("unknown"))),
    ]
}

#[test]
fn matrix_limits_order_and_copy_on_write() {
    let mut m = Matrix::new(columns(), 2).unwrap();
    m.push(&[V::Float(2.5)]);
    m.insert(0, &[V::Int(2), V::from("new")], true, true)
        .unwrap();
    let before = m.clone();
    m.insert(0, &[V::Int(10), V::from("high")], true, true)
        .unwrap();
    assert!(m.set(1, 2, &V::from("changed")));
    assert!(!m.set(1, 0, &V::Int(4)));
    assert!(m.insert(9, &[], true, true).is_err());
    assert_eq!(m.get(1, 0).unwrap().to_json(), json!("unknown"));
    assert_eq!(V::Matrix(m).to_json(), json!([[5, "high"], [2, "changed"]]));
    assert_eq!(
        V::Matrix(before).to_json(),
        json!([[2, "new"], [2, "unknown"]])
    );
    let mut duplicate = columns();
    duplicate.push(duplicate[0].clone());
    assert!(Matrix::new(duplicate, 0).is_err());
}

#[test]
fn slots_are_typed_and_isolated_between_runs() {
    use decyra_values::native::{Layout, SlotType};
    let shape = Matrix::new(columns(), 2).unwrap();
    let schema = Layout::new([
        ("rank".into(), SlotType::Scalar(columns().remove(0))),
        ("rows".into(), SlotType::Matrix(shape)),
        ("free".into(), SlotType::Untyped),
    ])
    .unwrap();
    let rank = schema.slot("rank").unwrap();
    let rows = schema.slot("rows").unwrap();
    let free = schema.slot("free").unwrap();
    let (mut a, b) = (schema.start(), schema.start());
    assert!(schema.slot("absent").is_none());
    assert!(a.set(usize::MAX, V::Int(2)).is_err());
    a.set(rank, V::from("3.5")).unwrap();
    a.set(free, V::Int(i64::MAX)).unwrap();
    a.set(rows, V::from(&json!([{"name":null,"rank":7},[1,"y"],2])))
        .unwrap();
    assert_eq!(a.get(rank).unwrap().to_json(), json!(4.0));
    assert_eq!(
        a.get(rows).unwrap().to_json(),
        json!([[5, "unknown"], [1, "y"]])
    );
    assert!(matches!(a.get(free), Some(V::Int(i64::MAX))));
    assert_eq!(b.get(rank).unwrap().to_json(), json!(0.0));
    assert_eq!(b.get(rows).unwrap().to_json(), json!([]));
    a.reset();
    assert!(matches!(a.get(free), Some(V::Blank)));
    assert_eq!(a.get(rows).unwrap().to_json(), json!([]));
    assert!(
        Layout::new([
            ("x".into(), SlotType::Untyped),
            ("x".into(), SlotType::Untyped)
        ])
        .is_err()
    );
}
