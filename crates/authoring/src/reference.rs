//! Render static project documentation in memory.

use crate::schema::{
    BACKGROUND, FALLBACK, FEED, HTTP, INPUT, KEEP_ALIVE, LIMITS, NAMES, OUTPUT, PIPELINE, SERVER,
    STREAM, SYNC_RESPONSE, Section, TENANTS, TLS, steps,
};

/// Every section, in the order of the page.
const ALL: [&Section; 15] = [
    &SERVER,
    &LIMITS,
    &HTTP,
    &TLS,
    &KEEP_ALIVE,
    &TENANTS,
    &STREAM,
    &INPUT,
    &NAMES,
    &BACKGROUND,
    &FEED,
    &FALLBACK,
    &PIPELINE,
    &OUTPUT,
    &SYNC_RESPONSE,
];

/// pages returns the server and step specifications without reading a project.
pub fn pages() -> Vec<(&'static str, String)> {
    vec![
        ("server-yaml.md", markdown()),
        ("steps.md", render(steps::TITLE, steps::INTRO, &steps::ALL)),
    ]
}

/// markdown describes the keys accepted by the project parser.
pub fn markdown() -> String {
    render(
        "Server and stream configuration",
        "Use `${setting:name}` and `${secret:name}` for external values.",
        &ALL,
    )
}

fn render(title: &str, intro: &str, sections: &[&Section]) -> String {
    let mut page = format!("# {title}\n\n{intro}\n");
    for section in sections {
        decyra_model::reference::section(&mut page, section);
    }
    page
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_steps_page_matches_the_lowering() {
        let mut page = super::steps::MAP.names();
        let mut ops = crate::steps::MAP_OPS.to_vec();
        page.sort_unstable();
        ops.sort_unstable();
        assert_eq!(page, ops);
        let mut lock = super::steps::LOCK.names();
        let mut accepted: Vec<&str> = crate::steps::lock::LEASE.to_vec();
        accepted.extend(["key", "steps", "if", "onLeaseError"]);
        lock.sort_unstable();
        accepted.sort_unstable();
        assert_eq!(lock, accepted);
    }
}
