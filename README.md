<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <img src="assets/logo.svg" alt="tackroom" width="480">
  </picture>
</p>

<p align="center">
  <a href="https://crates.io/crates/tackroom"><img src="https://img.shields.io/crates/v/tackroom" alt="crates.io"></a>
  <a href="https://docs.rs/tackroom"><img src="https://docs.rs/tackroom/badge.svg" alt="docs.rs"></a>
</p>

A Rust library that finds, installs and launches coding agent harnesses such as Claude Code, Codex, Gemini CLI and OpenCode, and runs any of them as an [Agent Client Protocol](https://agentclientprotocol.com) agent. It can also point a harness at your own OpenAI, Anthropic or Gemini compatible endpoint.

## Installation

```sh
cargo add tackroom
```

## Usage

```rust
use tackroom::{Api, Endpoint, Scope};

let codex = tackroom::harness("codex").unwrap();
let dir = std::path::PathBuf::from("agents/codex");

tackroom::install(codex, Scope::Portable(dir.clone()), None)?;
let mut agent = tackroom::open(codex, &dir)?;

if codex.supports(Api::OpenAiResponses) {
    let endpoint = Endpoint {
        base_url: "http://localhost:8080/v1".into(),
        api_key: "sk-local".into(),
        model: "gpt-oss-120b".into(),
    };

    agent.install.set_endpoint(Api::OpenAiResponses, &endpoint)?;
}

let child = agent.acp_command().unwrap().spawn()?;
```

## License

[MIT](LICENSE)
