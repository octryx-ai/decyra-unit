//! Changes to the rules of a rule set. A rule is asked for as `{base, when:
//! [{input, term, not}], then: [{output, term, weight}]}` (`weight` as the
//! rule base writes weights; left out: the full weight) and written in the
//! form its rule base uses: a row of a rule table whose columns hold all of
//! its inputs and results, else an `if` / `then` rule in `rules`.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::{deeper, number, written};

/// The edits for `kind` (`rule.add`, `rule.change`, `rule.remove`) on the
/// rule set with the model view `view`.
pub(super) fn edit(root: &Path, view: &Value, kind: &str, op: &Value) -> Result<Value, String> {
    if kind == "rule.add" {
        let rule = Rule::of(view, op)?;
        let base = base_of(view, op["base"].as_str().unwrap_or_default())?;
        let edits = vec![add(root, base, &rule)?];
        return Ok(json!({"edits": edits, "words": {"what": "rule.add", "base": base["name"]}}));
    }
    let index = op["index"]
        .as_u64()
        .ok_or("the change needs the rule's number: index")?;
    let (base, found) = find(view, index).ok_or_else(|| format!("the step has no rule {index}"))?;
    let place = found
        .get("place")
        .ok_or("the rule has no place in a file")?;
    if kind == "rule.remove" {
        let edits = [json!({"file": place["file"], "action": "remove", "path": place["path"]})];
        return Ok(
            json!({"edits": edits, "words": {"what": "rule.remove", "base": base["name"], "index": index}}),
        );
    }
    let rule = Rule::of(view, op)?;
    let edits = match found["source"].get("table") {
        Some(table) => {
            let table_place = deeper(&base["place"], &[json!("tables"), table.clone()]);
            let raw = written(root, &table_place).ok_or("the rule table could not be read")?;
            match rule.row(&raw) {
                Some(row) => vec![replace(place, &json!(row))],
                // It no longer fits its table: the row goes, the rule is written as if / then.
                None => vec![
                    json!({"file": place["file"], "action": "remove", "path": place["path"]}),
                    add(root, base, &rule)?,
                ],
            }
        }
        None => vec![replace(place, &rule.data())],
    };
    Ok(
        json!({"edits": edits, "words": {"what": "rule.change", "base": base["name"], "index": index}}),
    )
}

fn replace(place: &Value, value: &Value) -> Value {
    json!({"file": place["file"], "action": "replace", "path": place["path"], "value": value})
}

fn base_of<'v>(view: &'v Value, name: &str) -> Result<&'v Value, String> {
    let bases = view["ruleBases"].as_array().map_or(&[][..], Vec::as_slice);
    let found = bases.iter().find(|b| b["name"] == name);
    found
        .filter(|b| b.get("place").is_some())
        .ok_or_else(|| format!("the step has no group of rules '{name}'"))
}

/// The rule with the number `index` (counted through the rule bases) and its base.
fn find(view: &Value, index: u64) -> Option<(&Value, &Value)> {
    let mut left = usize::try_from(index).ok()?;
    for base in view["ruleBases"].as_array()? {
        let rules = base["rules"].as_array()?;
        if left < rules.len() {
            return Some((base, &rules[left]));
        }
        left -= rules.len();
    }
    None
}

/// The edit that adds `rule` to `base`: a row of the first table it fits,
/// else an `if` / `then` rule at the end of `rules`.
fn add(root: &Path, base: &Value, rule: &Rule) -> Result<Value, String> {
    let place = &base["place"];
    let raw = written(root, place).ok_or("the group of rules could not be read")?;
    let tables = raw["tables"].as_array().map_or(&[][..], Vec::as_slice);
    if let Some((t, row)) = tables
        .iter()
        .enumerate()
        .find_map(|(t, table)| Some((t, rule.row(table)?)))
    {
        let rows = deeper(place, &[json!("tables"), json!(t), json!("rows")]);
        return Ok(
            json!({"file": rows["file"], "action": "append", "path": rows["path"], "value": row}),
        );
    }
    Ok(match raw["rules"].as_array() {
        Some(list) if !list.is_empty() => {
            let rules = deeper(place, &[json!("rules")]);
            json!({"file": rules["file"], "action": "append", "path": rules["path"], "value": rule.data()})
        }
        _ => json!({"file": place["file"], "action": "set", "path": place["path"], "key": "rules",
                    "value": [rule.data()]}),
    })
}

/// A rule as asked for, checked against the rule set: its inputs, results
/// and terms exist.
struct Rule {
    /// (input, term, not)
    when: Vec<(String, String, bool)>,
    /// (output, term, weight as written)
    then: Vec<(String, String, Option<f64>)>,
}

impl Rule {
    fn of(view: &Value, op: &Value) -> Result<Self, String> {
        let has = |list: &str, name: &str, term: &str, what: &str| -> Result<(), String> {
            let vars = view[list].as_array().map_or(&[][..], Vec::as_slice);
            let var = (vars.iter().find(|v| v["name"] == name))
                .ok_or_else(|| format!("the rule set has no {what} '{name}'"))?;
            let terms = var["terms"].as_array().map_or(&[][..], Vec::as_slice);
            if terms.iter().any(|t| t["name"] == term) {
                Ok(())
            } else {
                Err(format!(
                    "the {what} '{name}' has no term '{term}'; add the term first"
                ))
            }
        };
        let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
        let mut when = Vec::new();
        for c in op["when"].as_array().map_or(&[][..], Vec::as_slice) {
            let (input, term) = (text(c, "input"), text(c, "term"));
            has("inputs", &input, &term, "input")?;
            when.push((input, term, c["not"] == true));
        }
        let mut then = Vec::new();
        for g in op["then"].as_array().map_or(&[][..], Vec::as_slice) {
            let (output, term) = (text(g, "output"), text(g, "term"));
            has("outputs", &output, &term, "result")?;
            let weight = g["weight"].as_f64();
            if weight.is_some_and(|w| !(w.is_finite() && w >= 0.0)) {
                return Err("a weight is a number of 0 or more".into());
            }
            then.push((output, term, weight));
        }
        if then.is_empty() {
            return Err("a rule gives at least one result".into());
        }
        Ok(Self { when, then })
    }

    /// The cell of an input: its term (`!term`: is not), several as a list.
    fn cell(&self, input: &str) -> Option<Value> {
        let terms: Vec<Value> = (self.when.iter())
            .filter(|(i, _, _)| i == input)
            .map(|(_, term, not)| {
                json!(if *not {
                    format!("!{term}")
                } else {
                    term.clone()
                })
            })
            .collect();
        match terms.len() {
            0 => None,
            1 => terms.into_iter().next(),
            _ => Some(Value::Array(terms)),
        }
    }

    /// What the rule gives a result: `term`, `[term, weight]`, or a list of them.
    fn given(&self, output: &str) -> Option<Value> {
        let one = |(_, term, weight): &(String, String, Option<f64>)| match weight {
            Some(w) => json!([term, number(*w)]),
            None => json!(term),
        };
        let all: Vec<Value> = self
            .then
            .iter()
            .filter(|(o, _, _)| o == output)
            .map(one)
            .collect();
        match all.len() {
            0 => None,
            1 => all.into_iter().next(),
            _ => Some(Value::Array(all)),
        }
    }

    /// The rule as `{if: {input: term}, then: {result: term}}`.
    fn data(&self) -> Value {
        let mut when = Map::new();
        for (input, _, _) in &self.when {
            if let Some(cell) = self.cell(input) {
                when.insert(input.clone(), cell);
            }
        }
        let mut then = Map::new();
        for (output, _, _) in &self.then {
            if let Some(given) = self.given(output) {
                then.insert(output.clone(), given);
            }
        }
        json!({"if": when, "then": then})
    }

    /// The rule as a row of `table` (as written: `columns`, `then`), when
    /// the table holds all of its inputs and results: a cell per column
    /// (`*`: any value), then per result its term with its weight.
    fn row(&self, table: &Value) -> Option<Vec<Value>> {
        let names = |v: &Value| -> Vec<String> {
            match v {
                Value::String(one) => vec![one.clone()],
                Value::Array(list) => list
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                _ => Vec::new(),
            }
        };
        let (columns, outputs) = (names(&table["columns"]), names(&table["then"]));
        let fits = self.when.iter().all(|(i, _, _)| columns.contains(i))
            && self.then.iter().all(|(o, _, _)| outputs.contains(o));
        if !fits || outputs.is_empty() {
            return None;
        }
        let mut row: Vec<Value> = (columns.iter())
            .map(|c| self.cell(c).unwrap_or_else(|| json!("*")))
            .collect();
        // One result with one term: the term, then its weight, as such tables are written.
        if let ([_], [(_, term, weight)]) = (outputs.as_slice(), self.then.as_slice()) {
            row.push(json!(term));
            row.extend(weight.map(number));
            return Some(row);
        }
        let given = |o: &String| self.given(o).unwrap_or_else(|| json!("*"));
        row.extend(outputs.iter().map(given));
        Some(row)
    }
}
