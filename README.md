# tackroom

A Rust library that finds, installs and launches coding agent harnesses such as Claude Code, Codex, Gemini CLI and OpenCode, and runs any of them as an [Agent Client Protocol](https://agentclientprotocol.com) (ACP) agent over stdio. `tackroom-cli` is a small CLI for trying the library by hand.

## Usage

```rust
use tackroom::{Api, Endpoint, Scope};

let codex = tackroom::harness("codex").unwrap();

let found = tackroom::scan([codex]);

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

`scan` finds installs on `PATH` and in the usual install directories. A portable install keeps its state in `<dir>/home` and is reopened later from the same directory with `open`. The library writes no files outside the install directories.

## Endpoints

`harness.supports(api)` tells whether a harness can use a custom endpoint for that API. `set_endpoint` then sets only the environment variables and arguments that the harness documents. Write `base_url` the way the vendor SDK expects it:

| `Api` | `base_url` |
|---|---|
| `OpenAi`, `OpenAiResponses` | with `/v1`, such as `https://api.openai.com/v1` |
| `Anthropic` | without `/v1`, such as `https://api.anthropic.com` |
| `Gemini` | origin only, such as `https://generativelanguage.googleapis.com` |

## Adding a harness

Add an entry to `crates/tackroom/src/harnesses/catalog.rs`. A harness with its own state lookup, usage reader or endpoint format gets a module beside it.

Licensed under [MIT](LICENSE).
