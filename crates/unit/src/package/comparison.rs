use super::{DOCS, PROGRAM, Slice};
use serde_json::{Value, json};
#[cfg(test)]
use std::collections::BTreeMap;

impl Slice {
    pub(crate) fn comparison(&self, other: &Self, same_set: bool) -> Value {
        let interface = same_set
            && self.pipeline == other.pipeline
            && self.step == other.step
            && self.interface == other.interface;
        let program = self.files.get(PROGRAM) == other.files.get(PROGRAM);
        let docs = self.files.get(DOCS) == other.files.get(DOCS);
        let mut formatted = 0;
        let mut different = 0;
        for (path, left) in &self.files {
            let Some(right) = other.files.get(path) else {
                different += 1;
                continue;
            };
            if left == right {
                continue;
            }
            if path != DOCS && decyra_model::data_file::is_yaml(path) {
                let parse =
                    |text| decyra_model::data_file::parse(path, text).map(|v| v.to_string());
                if matches!((parse(left), parse(right)), (Ok(a), Ok(b)) if a == b) {
                    formatted += 1;
                    continue;
                }
            }
            different += 1;
        }
        different += other
            .files
            .keys()
            .filter(|p| !self.files.contains_key(*p))
            .count();
        json!({"equal":interface && different == 0, "interface":interface, "program":program,
            "documents":docs, "files":self.files.len(), "formatted":formatted, "different":different})
    }
}

#[cfg(test)]
mod comparison_tests {
    use super::*;

    fn sample(model: &str) -> Slice {
        Slice {
            files: BTreeMap::from([
                (PROGRAM.into(), "program".into()),
                (DOCS.into(), "docs".into()),
                ("model.yaml".into(), model.into()),
            ]),
            pipeline: "pipeline".into(),
            step: "score".into(),
            interface: json!({"outputs":["score"]}),
        }
    }

    #[test]
    fn comparison_preserves_order_types_and_program() {
        let unit = sample("a: [1, 2]\nb: true");
        let mut other = sample("{a: [1,2], b: true}");
        assert_eq!(unit.comparison(&other, true)["equal"], true);
        assert_eq!(unit.comparison(&other, false)["equal"], false);
        for text in [
            "a: [2, 1]\nb: true",
            "a: [1, 2]\nb: 'true'",
            "b: true\na: [1, 2]",
            "invalid: [",
        ] {
            assert_eq!(unit.comparison(&sample(text), true)["equal"], false);
        }
        other.files.insert(PROGRAM.into(), "changed".into());
        assert_eq!(unit.comparison(&other, true)["equal"], false);
        other.files.remove(PROGRAM);
        assert_eq!(unit.comparison(&other, true)["equal"], false);
        assert_eq!(other.comparison(&unit, true)["equal"], false);
    }
}
