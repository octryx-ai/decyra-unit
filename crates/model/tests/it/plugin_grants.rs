//! HTTP grants of plugins: base URLs checked at load, requests matched on
//! scheme, host, port and whole path segments.

use decyra_model::plugin::HttpGrant;

fn allows(grant: &str, url: &str) -> bool {
    let grant = HttpGrant::parse(grant).expect("grant");
    grant.allows(&url::Url::parse(url).expect("url"))
}

#[test]
fn a_grant_allows_only_its_origin_and_path() {
    let grant = "https://api.example.test/v1/";
    assert!(allows(grant, "https://api.example.test/v1/score?id=1"));
    assert!(allows(grant, "https://API.example.test:443/v1/"));
    for url in [
        "https://api.example.test.other.test/v1/",
        "https://api.example.test@other.test/v1/",
        "https://user:pw@api.example.test/v1/",
        "https://api.example.test/v1x",
        "https://api.example.test/v1",
        "https://api.example.test/v1/../admin",
        "https://api.example.test:8443/v1/",
        "http://api.example.test/v1/",
    ] {
        assert!(!allows(grant, url), "{url}");
    }
    assert!(allows(
        "https://api.example.test",
        "https://api.example.test/anything"
    ));
}

#[test]
fn a_grant_must_be_a_base_url() {
    for grant in [
        "https://api.example.test/v1",
        "api.example.test/v1/",
        "ftp://api.example.test/",
        "https://u@api.example.test/",
        "https://api.example.test/?q=1",
        "file:///etc/",
    ] {
        assert!(HttpGrant::parse(grant).is_err(), "{grant}");
    }
}

#[test]
fn a_bundle_with_a_bad_grant_does_not_load() {
    let dir = tempdir();
    std::fs::write(
        dir.join("plugin.yaml"),
        "apiVersion: decyra.io/v1alpha1\nkind: Plugin\nmetadata: {name: p}\n\
         spec: {version: 1.0.0, grants: {http: [\"https://api.example.test/v1\"]}}\n",
    )
    .expect("write");
    let error = decyra_model::load_dir(&dir).expect_err("refused");
    assert!(
        error.to_string().contains("must be empty or end in '/'"),
        "{error}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

fn tempdir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("decyra-grant-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}
