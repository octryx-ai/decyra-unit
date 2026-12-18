//! `Listener`: at most one per bundle; certificate material only as
//! references (the key only as a secret); defaults equal plain HTTP today.

use decyra_model::{Code, Diagnostic, load_dir_partly};

use crate::support::dir_with;

fn listener(name: &str, spec: &str) -> String {
    format!(
        "apiVersion: decyra.io/v1alpha1\nkind: Listener\nmetadata: {{name: {name}}}\nspec: {spec}\n"
    )
}

fn problems(files: &[(&str, &str)]) -> Vec<Diagnostic> {
    let dir = dir_with(files);
    let (_, diagnostics) = load_dir_partly(&dir).expect("readable");
    std::fs::remove_dir_all(&dir).ok();
    diagnostics
}

fn messages(found: &[Diagnostic]) -> Vec<(Code, String)> {
    found.iter().map(|d| (d.code, d.message.clone())).collect()
}

#[test]
fn a_listener_with_references_loads_with_its_defaults() {
    let spec = "{tls: {cert: \"${setting:tls-cert}\", key: \"${secret:tls-key}\", \
                clientCa: \"${secret:client-ca}\"}}";
    let dir = dir_with(&[("listener.yaml", &listener("api", spec))]);
    let (bundle, diagnostics) = load_dir_partly(&dir).expect("readable");
    std::fs::remove_dir_all(&dir).ok();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let spec = &bundle.listener().expect("the listener").spec;
    let tls = spec.tls.as_ref().unwrap();
    assert_eq!(
        tls.client_auth, None,
        "required is the default with clientCa"
    );
    assert!(spec.keep_alive.enabled && spec.keep_alive.idle_seconds.is_none());
    assert!(spec.http2);
}

#[test]
fn pem_in_the_bundle_and_a_key_from_a_setting_are_refused() {
    let spec = "{tls: {cert: \"-----BEGIN CERTIFICATE-----\", key: \"${setting:tls-key}\", \
                clientAuth: optional}}";
    let found = messages(&problems(&[("listener.yaml", &listener("api", spec))]));
    assert_eq!(
        found,
        vec![
            (
                Code::Spec,
                "cert: expected a ${secret:name} or ${setting:name} reference, never the PEM itself"
                    .to_owned()
            ),
            (
                Code::Spec,
                "key: expected a ${secret:name} reference, never the PEM itself".to_owned()
            ),
            (Code::Spec, "clientAuth only with clientCa".to_owned()),
        ]
    );
}

#[test]
fn two_listeners_and_a_wrong_idle_limit_are_refused() {
    let one = listener("a", "{keepAlive: {enabled: false, idleSeconds: 5}}");
    let two = listener("b", "{http2: false}");
    let found = messages(&problems(&[("a.yaml", &one), ("b.yaml", &two)]));
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].0, Code::Duplicate);
    assert_eq!(
        found[1],
        (
            Code::Spec,
            "idleSeconds only with keep-alive enabled".to_owned()
        )
    );
}
