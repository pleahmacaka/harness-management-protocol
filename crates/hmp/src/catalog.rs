use std::path::PathBuf;
use std::process::Command;

use crate::{
    AcpSupport, Detected, Harness, Install, Package, Source, Vars, adapter, env_or_home,
    find_adapter, home_join, native, native_command,
};

pub(crate) enum Acp {
    Native {
        args: &'static [&'static str],
        env: &'static [(&'static str, &'static str)],
    },
    Adapter {
        bin: &'static str,
        registry_id: &'static str,
    },
    None,
}

pub(crate) struct Spec {
    id: &'static str,
    bins: &'static [&'static str],
    acp: Acp,
    package: Package,
    vars: Vars,
    state_home: &'static [&'static str],
}

impl Spec {
    fn state_dir(&self, install: &Install) -> Option<PathBuf> {
        if self.state_home.is_empty() {
            return None;
        }

        match self.vars.state_dir {
            Some(var) => env_or_home(install, var, self.state_home),
            None => home_join(self.state_home),
        }
    }
}

impl Harness for Spec {
    fn id(&self) -> &'static str {
        self.id
    }

    fn bin_names(&self) -> &'static [&'static str] {
        self.bins
    }

    fn package(&self) -> Package {
        self.package
    }

    fn vars(&self) -> Vars {
        self.vars
    }

    fn probe(&self, install: Install, source: Source) -> Detected {
        let acp = match self.acp {
            Acp::Native { args, .. } => native(args),
            Acp::Adapter { bin, registry_id } => find_adapter(bin, registry_id),
            Acp::None => AcpSupport::None,
        };

        Detected {
            state_dir: self.state_dir(&install),
            install,
            source,
            logged_in: None,
            acp,
        }
    }

    fn acp_command(&self, detected: &Detected) -> Option<Command> {
        let mut command = native_command(detected).or_else(|| adapter(detected))?;

        if let Acp::Native { env, .. } = self.acp {
            command.envs(env.iter().copied());
        }

        Some(command)
    }
}

const fn native_cli(
    id: &'static str,
    bins: &'static [&'static str],
    args: &'static [&'static str],
) -> Spec {
    Spec {
        id,
        bins,
        acp: Acp::Native { args, env: &[] },
        package: Package::None,
        vars: Vars::NONE,
        state_home: &[],
    }
}

const fn npm(spec: Spec, package: &'static str) -> Spec {
    Spec {
        package: Package::Npm(package),
        ..spec
    }
}

const fn uv(spec: Spec, package: &'static str) -> Spec {
    Spec {
        package: Package::Uv(package),
        ..spec
    }
}

const fn binary(spec: Spec, registry_id: &'static str) -> Spec {
    Spec {
        package: Package::Registry(registry_id),
        ..spec
    }
}

const fn with_state(spec: Spec, state_home: &'static [&'static str]) -> Spec {
    Spec { state_home, ..spec }
}

pub(crate) static SPECS: &[Spec] = &[
    Spec {
        vars: Vars {
            state_dir: Some("PI_CODING_AGENT_DIR"),
            ..Vars::NONE
        },
        ..npm(
            with_state(native_cli("omp", &["omp"], &["acp"]), &[".omp", "agent"]),
            "@oh-my-pi/pi-coding-agent",
        )
    },
    Spec {
        vars: Vars {
            api_key: Some("GEMINI_API_KEY"),
            model: Some("GEMINI_MODEL"),
            ..Vars::NONE
        },
        ..npm(
            with_state(native_cli("gemini", &["gemini"], &["--acp"]), &[".gemini"]),
            "@google/gemini-cli",
        )
    },
    npm(
        with_state(
            native_cli("copilot", &["copilot"], &["--acp"]),
            &[".copilot"],
        ),
        "@github/copilot",
    ),
    binary(
        with_state(
            native_cli("cursor", &["cursor-agent"], &["acp"]),
            &[".cursor"],
        ),
        "cursor",
    ),
    Spec {
        package: Package::Manifest {
            base: "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app",
            member: "antigravity",
        },
        ..with_state(
            native_cli("antigravity", &["agy"], &["acp"]),
            &[".gemini", "antigravity-cli"],
        )
    },
    Spec {
        vars: Vars {
            state_dir: Some("QWEN_HOME"),
            api_key: Some("OPENAI_API_KEY"),
            base_url: Some("OPENAI_BASE_URL"),
            model: Some("OPENAI_MODEL"),
            ..Vars::NONE
        },
        ..npm(
            with_state(native_cli("qwen", &["qwen"], &["--acp"]), &[".qwen"]),
            "@qwen-code/qwen-code",
        )
    },
    npm(
        with_state(native_cli("kimi", &["kimi"], &["acp"]), &[".kimi"]),
        "@moonshot-ai/kimi-code",
    ),
    npm(
        with_state(
            native_cli(
                "droid",
                &["droid"],
                &["exec", "--output-format", "acp-daemon"],
            ),
            &[".factory"],
        ),
        "droid",
    ),
    npm(
        with_state(native_cli("auggie", &["auggie"], &["--acp"]), &[".augment"]),
        "@augmentcode/auggie",
    ),
    npm(
        with_state(native_cli("cline", &["cline"], &["--acp"]), &[".cline"]),
        "cline",
    ),
    npm(
        with_state(
            native_cli("codebuddy", &["codebuddy", "cbc"], &["--acp"]),
            &[".codebuddy"],
        ),
        "@tencent-ai/codebuddy-code",
    ),
    npm(
        with_state(
            native_cli("grok", &["grok"], &["agent", "stdio"]),
            &[".grok"],
        ),
        "@xai-official/grok",
    ),
    uv(
        with_state(
            native_cli("openhands", &["openhands"], &["acp"]),
            &[".openhands"],
        ),
        "openhands",
    ),
    npm(
        native_cli("kilo", &["kilo", "kilocode"], &["acp"]),
        "@kilocode/cli",
    ),
    binary(native_cli("devin", &["devin"], &["acp"]), "devin"),
    binary(native_cli("kiro", &["kiro-cli"], &["acp"]), "kiro"),
    binary(native_cli("junie", &["junie"], &["--acp=true"]), "junie"),
    npm(
        native_cli("qoder", &["qodercli", "qoder"], &["--acp"]),
        "@qoder-ai/qodercli",
    ),
    binary(native_cli("poolside", &["pool"], &["acp"]), "poolside"),
    binary(
        native_cli("cortex", &["cortex"], &["acp", "serve"]),
        "cortex-code",
    ),
    npm(native_cli("bob", &["bob"], &["acp"]), "@ibm/bob"),
    binary(
        native_cli("autohand", &["autohand"], &["--acp"]),
        "autohand",
    ),
    npm(native_cli("dimcode", &["dimcode"], &["acp"]), "dimcode"),
    npm(native_cli("dirac", &["dirac"], &["--acp"]), "dirac-cli"),
    npm(native_cli("nova", &["nova"], &["acp"]), "@compass-ai/nova"),
    binary(
        native_cli("kimchi", &["kimchi"], &["--mode", "acp"]),
        "kimchi",
    ),
    binary(native_cli("crow-cli", &["crow-cli"], &["acp"]), "crow-cli"),
    binary(native_cli("stakpak", &["stakpak"], &["acp"]), "stakpak"),
    Spec {
        acp: Acp::Native {
            args: &["acp"],
            env: &[("VT_ACP_ENABLED", "1")],
        },
        ..binary(native_cli("vtcode", &["vtcode"], &[]), "vtcode")
    },
    Spec {
        acp: Acp::Native {
            args: &["acp"],
            env: &[("MUSE_EXPERIMENTAL_ACP", "on")],
        },
        ..binary(native_cli("muse", &["muse"], &[]), "muse-code")
    },
    Spec {
        acp: Acp::Adapter {
            bin: "amp-acp",
            registry_id: "amp-acp",
        },
        ..npm(native_cli("amp", &["amp"], &[]), "@sourcegraph/amp")
    },
    Spec {
        acp: Acp::Adapter {
            bin: "vibe-acp",
            registry_id: "mistral-vibe",
        },
        ..uv(
            with_state(native_cli("vibe", &["vibe"], &[]), &[".vibe"]),
            "mistral-vibe",
        )
    },
    Spec {
        acp: Acp::Adapter {
            bin: "letta-acp",
            registry_id: "letta-acp",
        },
        ..npm(native_cli("letta", &["letta"], &[]), "@letta-ai/letta-code")
    },
    Spec {
        acp: Acp::None,
        ..uv(native_cli("aider", &["aider"], &[]), "aider-chat")
    },
    Spec {
        acp: Acp::None,
        ..npm(native_cli("crush", &["crush"], &[]), "@charmland/crush")
    },
];
