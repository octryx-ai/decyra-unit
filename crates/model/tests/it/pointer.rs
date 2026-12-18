//! Pointer files: the Git LFS pointer format, resolved while loading; the
//! digest covers the pointer, not the content.

use std::collections::HashMap;

use decyra_model::{Code, Pointer, Resolve, digest_dir, load_dir, load_dir_with, pointers_dir};

const SHA: &str = "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";

struct Objects(HashMap<String, Vec<u8>>);

impl Resolve for Objects {
    fn bytes(&self, pointer: &Pointer) -> Result<Vec<u8>, String> {
        self.0
            .get(&pointer.sha256)
            .cloned()
            .ok_or_else(|| "not there".into())
    }
}

#[test]
fn pointers_are_git_lfs_pointer_files() {
    // The example of the Git LFS specification, byte for byte.
    let text =
        format!("version https://git-lfs.github.com/spec/v1\noid sha256:{SHA}\nsize 12345\n");
    let pointer = Pointer::detect(text.as_bytes()).unwrap().unwrap();
    assert_eq!((pointer.sha256.as_str(), pointer.size), (SHA, 12345));
    assert_eq!(pointer.text(), text);
    assert!(
        Pointer::detect(b"{\"version\": 1}").is_none(),
        "other files are content"
    );
    let broken = [
        format!("version https://git-lfs.github.com/spec/v1\noid sha256:{SHA}\n"),
        format!(
            "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 1\n",
            SHA.to_uppercase()
        ),
        format!(
            "version https://git-lfs.github.com/spec/v1\next-0-foo sha256:{SHA}\noid sha256:{SHA}\nsize 1\n"
        ),
        format!("version https://git-lfs.github.com/spec/v1\noid sha256:{SHA}\nsize 1"),
    ];
    for text in broken {
        assert!(Pointer::detect(text.as_bytes()).unwrap().is_err(), "{text}");
    }
}

#[test]
fn pointer_files_load_as_their_content() {
    let dir = std::env::temp_dir().join(format!(
        "decyra-pointer-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
    ));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(dir.join("bundle.yaml"), "").unwrap();
    let content = vec![0_u8, 1, 2, 255];
    let pointer = Pointer {
        sha256: SHA.into(),
        size: content.len() as u64,
    };
    std::fs::write(dir.join("data/table.bin"), pointer.text()).unwrap();

    let objects = Objects(HashMap::from([(SHA.to_owned(), content.clone())]));
    let bundle = load_dir_with(&dir, &objects).expect("loads");
    assert_eq!(bundle.bytes("data/table.bin"), Some(&content[..]));
    assert_eq!(bundle.artifacts["data/table.bin"], pointer);
    assert_eq!(
        bundle.digest,
        digest_dir(&dir).unwrap(),
        "the digest is the pointer's"
    );
    assert_eq!(
        pointers_dir(&dir).unwrap().into_keys().collect::<Vec<_>>(),
        ["data/table.bin"]
    );

    unresolved_pointers_are_problems(&dir, &objects);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Without a store, without the object, or a broken pointer: a problem
/// that names the file.
fn unresolved_pointers_are_problems(dir: &std::path::Path, objects: &Objects) {
    let error = load_dir(dir).unwrap_err();
    let problem = &error.diagnostics[0];
    assert_eq!(
        (problem.code, problem.at.as_str()),
        (Code::Artifact, "data/table.bin")
    );
    assert!(
        problem.message.contains("none is configured"),
        "{}",
        problem.message
    );

    let missing = load_dir_with(dir, &Objects(HashMap::new())).unwrap_err();
    assert_eq!(missing.diagnostics[0].message, "not there");
    std::fs::write(
        dir.join("data/table.bin"),
        "version https://git-lfs.github.com/spec/v1\noid md5:x\nsize 1\n",
    )
    .unwrap();
    let invalid = load_dir_with(dir, objects).unwrap_err();
    assert_eq!(invalid.diagnostics[0].code, Code::Artifact);
}
