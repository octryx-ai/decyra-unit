#![cfg(feature = "project-docs")]

#[test]
fn the_reference_pages_are_current() {
    for (file, generated) in decyra_authoring::reference::pages() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/reference");
        let saved = std::fs::read_to_string(dir.join(file)).expect("missing reference page");
        assert!(saved == generated, "{file} differs from the project schema");
    }
}
