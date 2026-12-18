//! Compressed files load at the path without `.gz`/`.zst`, bounded; the
//! digest covers the stored bytes.

use std::collections::HashMap;
use std::io::Write as _;

use decyra_model::{Code, Pointer, Resolve, digest_dir, load_dir, load_dir_with};

/// No store, a small unpack limit.
struct Small;

impl Resolve for Small {
    fn bytes(&self, _: &Pointer) -> Result<Vec<u8>, String> {
        Err("no store".into())
    }
    fn max_inflated_bytes(&self) -> u64 {
        1000
    }
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

#[test]
fn compressed_files_load_unpacked_and_bounded() {
    let dir = std::env::temp_dir().join(format!("decyra-compressed-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let table = b"{\"rows\": [1, 2, 3]}".repeat(100);
    std::fs::write(dir.join("data/a.json.gz"), gzip(&table)).unwrap();
    std::fs::write(
        dir.join("data/b.bin.zst"),
        zstd::encode_all(&[0_u8, 255, 7][..], 3).unwrap(),
    )
    .unwrap();
    let bundle = load_dir(&dir).unwrap();
    assert_eq!(bundle.bytes("data/a.json"), Some(&table[..]));
    assert_eq!(bundle.bytes("data/b.bin"), Some(&[0_u8, 255, 7][..]));
    assert_eq!(
        bundle.bytes("data/a.json.gz"),
        None,
        "only the unpacked name"
    );
    assert_eq!(
        bundle.digest,
        digest_dir(&dir).unwrap(),
        "over the stored bytes"
    );

    let error = load_dir_with(&dir, &Small).unwrap_err();
    let problem = &error.diagnostics[0];
    assert_eq!(problem.at, "data/a.json.gz");
    assert!(
        problem.message.contains("more than 1000 bytes"),
        "{}",
        problem.message
    );

    refused(&dir);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Beside its plain name, or not what its suffix says: refused.
fn refused(dir: &std::path::Path) {
    std::fs::write(dir.join("data/a.json"), "{}").unwrap();
    std::fs::write(dir.join("data/c.json.zst"), "not compressed").unwrap();
    let error = load_dir(dir).unwrap_err();
    let found: HashMap<&str, Code> = error
        .diagnostics
        .iter()
        .map(|d| (d.at.as_str(), d.code))
        .collect();
    assert_eq!(found.get("data/a.json.gz"), Some(&Code::Duplicate));
    assert_eq!(found.get("data/c.json.zst"), Some(&Code::Io));
}
