//! The model blocks of a calculation unit without the processor: category
//! tables (`classify`), conditions and aggregates over rows
//! (`matrix_filter`) and fuzzy rule sets (`fuzzy`). Each model is parsed
//! once and evaluated on plain values; `modules/scoring` wraps them as
//! blocks of the processor.

use decyra_values::DecyraValue as Dynamic;

type ImmutableString = String;

mod native;

fn string_value(v: &Dynamic) -> Option<String> {
    if let Dynamic::Text(s) = v {
        Some(s.to_string())
    } else {
        None
    }
}

fn json_value(v: &Dynamic) -> serde_json::Value {
    v.to_json()
}
pub mod block;
pub mod catalogue;
pub mod classify;
pub mod defaults;
pub mod forms;
pub mod fuzzy;
pub mod matrix_filter;
pub mod ports;
#[path = "native/read.rs"]
pub mod read;
#[path = "native/record.rs"]
pub mod record;
mod view;

pub use view::view;

/// A result whose error is a message.
pub type Fallible<T> = Result<T, String>;

/// A configuration read strictly (an unknown field fails), as the
/// processor reads block settings.
pub(crate) fn parse_config<T: serde::de::DeserializeOwned>(
    config: &serde_json::Map<String, serde_json::Value>,
) -> Fallible<T> {
    decyra_values::typed::parse(serde_json::Value::Object(config.clone()))
}

#[cfg(test)]
mod fixtures {
    use super::Dynamic;
    use serde_json::Value;
    pub fn input(value: impl std::borrow::Borrow<Value>) -> Dynamic {
        Dynamic::from(value.borrow())
    }
    pub fn output(value: &Dynamic) -> Value {
        value.to_json()
    }
}
