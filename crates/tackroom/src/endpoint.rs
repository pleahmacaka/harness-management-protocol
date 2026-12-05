use std::fmt;

use crate::{Harness, Install};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    OpenAi,
    OpenAiResponses,
    Anthropic,
    Gemini,
}

impl Api {
    pub const ALL: [Api; 4] = [
        Api::OpenAi,
        Api::OpenAiResponses,
        Api::Anthropic,
        Api::Gemini,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Api::OpenAi => "openai",
            Api::OpenAiResponses => "openai-responses",
            Api::Anthropic => "anthropic",
            Api::Gemini => "gemini",
        }
    }
}

#[derive(Clone)]
pub struct Endpoint {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

impl Endpoint {
    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}/{path}", self.base_url.trim_end_matches('/'))
    }
}

impl fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Endpoint")
            .field("base_url", &self.base_url)
            .field("api_key", &"***")
            .field("model", &self.model)
            .finish()
    }
}

#[derive(Clone, Copy)]
pub struct Route {
    pub api: Api,
    apply: fn(&Endpoint, &mut Install),
}

impl Route {
    pub const fn new(api: Api, apply: fn(&Endpoint, &mut Install)) -> Self {
        Route { api, apply }
    }
}

impl fmt::Debug for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Route").field(&self.api).finish()
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{harness} cannot use a custom {} endpoint", api.name())]
pub struct Unsupported {
    pub harness: &'static str,
    pub api: Api,
}

impl Harness {
    pub fn apis(&self) -> impl Iterator<Item = Api> {
        self.routes.iter().map(|r| r.api)
    }

    pub fn supports(&self, api: Api) -> bool {
        self.apis().any(|a| a == api)
    }
}

impl Install {
    pub fn set_endpoint(&mut self, api: Api, endpoint: &Endpoint) -> Result<(), Unsupported> {
        let harness = self.harness;
        let route = harness
            .routes
            .iter()
            .find(|r| r.api == api)
            .ok_or(Unsupported {
                harness: harness.id,
                api,
            })?;

        (route.apply)(endpoint, self);

        Ok(())
    }

    pub(crate) fn set(&mut self, var: &str, value: impl Into<String>) {
        self.env.insert(var.to_owned(), value.into());
    }

    pub(crate) fn arg(&mut self, flag: &str, value: impl Into<String>) {
        self.args.extend([flag.to_owned(), value.into()]);
    }
}
