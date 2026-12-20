//! Which logo and colours stand for which AI service.

use crate::model::Provider;

#[derive(Debug, PartialEq)]
pub struct Brand {
    /// A file in `static/logos`, without ".svg".
    pub logo: Option<&'static str>,
    /// Ring colours, from the outer ring inwards.
    pub rings: [&'static str; 2],
    /// Lower-case words that identify the service in a typed name.
    names: &'static [&'static str],
}

const fn brand(logo: &'static str, rings: [&'static str; 2], names: &'static [&'static str]) -> Brand {
    Brand { logo: Some(logo), rings, names }
}

const SILVER: [&str; 2] = ["#b4c0de", "#7f8db5"];
const UNKNOWN: Brand = Brand { logo: None, rings: ["#8fa3d8", "#c9d4f5"], names: &[] };

/// Longer and more specific names come before the ones they contain.
pub const ALL: &[Brand] = &[
    brand("claude", ["#f0794a", "#ffc29c"], &["claude", "anthropic"]),
    brand("openai", ["#2fc795", "#97ead0"], &["chatgpt", "chat gpt", "openai", "codex"]),
    brand("gemini", ["#5b93ff", "#b8d1ff"], &["gemini", "antigravity"]),
    brand("deepseek", ["#7c8cff", "#c6cdff"], &["deepseek"]),
    brand("perplexity", ["#2fb8c6", "#a1e6ed"], &["perplexity"]),
    brand("grok", SILVER, &["grok"]),
    brand("githubcopilot", ["#b58cff", "#dccbff"], &["github"]),
    brand("copilot", ["#4fb0f5", "#b3dffd"], &["copilot"]),
    brand("cursor", SILVER, &["cursor"]),
    brand("mistral", ["#ff8a3d", "#ffcaa3"], &["mistral", "le chat"]),
    brand("kimi", ["#5fa8ff", "#bcd9ff"], &["kimi", "moonshot"]),
    brand("qwen", ["#8f80ff", "#cfc8ff"], &["qwen"]),
    brand("meta", ["#4c96ff", "#b4d4ff"], &["meta ai", "llama"]),
    brand("midjourney", SILVER, &["midjourney"]),
    brand("notebooklm", SILVER, &["notebooklm", "notebook lm"]),
    brand("poe", ["#a584ff", "#d8caff"], &["poe"]),
    brand("zai", ["#6f95ff", "#c0d0ff"], &["z.ai", "glm", "zai"]),
    brand("windsurf", ["#35c9a5", "#9fead8"], &["windsurf"]),
    brand("v0", SILVER, &["v0"]),
    brand("openrouter", ["#98a6ff", "#d0d7ff"], &["openrouter"]),
    brand("huggingface", ["#ffd257", "#ffeab0"], &["hugging"]),
];

pub fn of(provider: Provider, name: &str) -> &'static Brand {
    match provider {
        Provider::Claude => &ALL[0],
        Provider::Codex => &ALL[1],
        Provider::Antigravity => &ALL[2],
        Provider::DeepSeek => &ALL[3],
        Provider::Manual => {
            let name = name.to_lowercase();
            ALL.iter().find(|b| b.names.iter().any(|n| name.contains(n))).unwrap_or(&UNKNOWN)
        }
    }
}

pub fn logo_file(name: &str) -> Option<&'static [u8]> {
    macro_rules! files {
        ($($file:literal)*) => {
            match name { $(concat!($file, ".svg") => Some(include_bytes!(concat!("../static/logos/", $file, ".svg"))),)* _ => None }
        };
    }
    files!("claude" "openai" "gemini" "deepseek" "perplexity" "grok" "githubcopilot" "copilot" "cursor" "mistral" "kimi"
        "qwen" "meta" "midjourney" "notebooklm" "poe" "zai" "windsurf" "v0" "openrouter" "huggingface")
}
