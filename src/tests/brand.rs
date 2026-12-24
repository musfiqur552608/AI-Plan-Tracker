use crate::brand;
use crate::model::Provider;

#[test]
fn automatic_services_keep_their_look_whatever_they_are_called() {
    assert_eq!(brand::of(Provider::Claude, "অফিসের একাউন্ট").logo, Some("claude"));
    assert_eq!(brand::of(Provider::Codex, "x").logo, Some("openai"));
    assert_eq!(brand::of(Provider::Antigravity, "x").logo, Some("gemini"));
    assert_eq!(brand::of(Provider::Manual, "DeepSeek").logo, Some("deepseek"), "written by hand since December 2026");
}

#[test]
fn typed_plans_are_recognised_by_name() {
    for (name, logo) in [
        ("Perplexity Pro", "perplexity"), ("SuperGrok", "grok"), ("GitHub Copilot", "githubcopilot"), ("Copilot", "copilot"),
        ("ChatGPT free", "openai"), ("chat gpt", "openai"), ("Gemini app", "gemini"), ("GLM (Z.ai)", "zai"), ("Claude 2", "claude"),
    ] {
        assert_eq!(brand::of(Provider::Manual, name).logo, Some(logo), "{name}");
    }
    assert_eq!(brand::of(Provider::Manual, "আমার AI").logo, None);
    assert_eq!(brand::of(Provider::Manual, "Deep thoughts").logo, None);
}

#[test]
fn every_logo_is_in_the_program() {
    for brand in brand::ALL {
        let file = brand.logo.unwrap();
        assert!(brand::logo_file(&format!("{file}.svg")).is_some(), "{file}");
    }
    assert!(brand::logo_file("../app.css").is_none());
}
