//! What happened inside the model blocks of one run: for the workbench's
//! view of a case. The run is the unit's own; each block is then asked
//! about the very input it was called with.

use serde_json::{Map, Value};

use crate::Unit;

impl Unit {
    /// As `full_record`, with what happened inside every model block the
    /// run called, by block name (`decyra_models::block::Block::detail`: a
    /// rule set's term degrees and rules, a classifier's rows, a filter's
    /// rows and which counted). A block called more than once (in a loop)
    /// is told for its first call.
    pub fn details(
        &self,
        event: &Value,
        stream: &Value,
        now: i64,
    ) -> Result<(Value, Map<String, Value>), String> {
        let (record, calls) = crate::blocks::noting(|| self.full_record(event, stream, now));
        let record = record?;
        let mut details = Map::new();
        for (name, input) in &calls {
            if details.contains_key(name) {
                continue;
            }
            if let Some(Ok(detail)) = self.models.get(name).map(|block| block.detail(input)) {
                details.insert(name.clone(), detail);
            }
        }
        Ok((record, details))
    }
}
