use std::path::PathBuf;

use tackroom::{Api, Endpoint, HARNESSES, Harness, Install, Route, Unsupported};

fn fixture() -> Install {
    static ROUTES: [Route; 1] = [Route::new(Api::OpenAi, |e, i| {
        i.env.insert("FIXTURE_BASE_URL".into(), e.base_url.clone());
        i.args.push(e.model.clone());
    })];

    let harness: &'static Harness = Box::leak(Box::new(
        Harness::npm("fixture", &["fixture"], "fixture").routes(&ROUTES),
    ));

    Install::new(harness, PathBuf::from("fixture"))
}

pub fn endpoint(base_url: &str) -> Endpoint {
    Endpoint {
        base_url: base_url.into(),
        api_key: "sk-local".into(),
        model: "local-model".into(),
    }
}

#[test]
fn applies_the_route_of_the_requested_api() {
    let mut install = fixture();

    install
        .set_endpoint(Api::OpenAi, &endpoint("http://localhost:8080/v1"))
        .unwrap();

    assert_eq!(install.env["FIXTURE_BASE_URL"], "http://localhost:8080/v1");
    assert_eq!(install.args, ["local-model"]);
}

#[test]
fn rejects_api_without_route_and_changes_nothing() {
    let mut install = fixture();

    let result = install.set_endpoint(Api::Anthropic, &endpoint("http://localhost"));

    assert!(matches!(
        result,
        Err(Unsupported {
            api: Api::Anthropic,
            ..
        })
    ));
    assert!(install.env.is_empty() && install.args.is_empty());
}

#[test]
fn api_key_never_appears_in_debug_output() {
    let printed = format!("{:?}", endpoint("http://localhost"));

    assert!(!printed.contains("sk-local"));
    assert!(printed.contains("***"));
}

#[test]
fn every_harness_reports_its_apis() {
    let supported = |id: &str| {
        let h = HARNESSES.iter().find(|h| h.id == id).unwrap();

        Api::ALL
            .into_iter()
            .filter(|&api| h.supports(api))
            .collect::<Vec<_>>()
    };

    assert_eq!(supported("claude-code"), [Api::Anthropic]);
    assert_eq!(supported("codex"), [Api::OpenAiResponses]);
    assert_eq!(supported("gemini"), [Api::Gemini]);
    assert!(supported("cursor").is_empty());
}
