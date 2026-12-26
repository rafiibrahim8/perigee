//! Runs the commands of administrators around starting and stopping.

use std::{path::Path, process::Command, sync::atomic::AtomicBool, time::Duration};

use perigee_core::{
    config::{ConfigOptions, expand_hook},
    model::{Hooks, Interface},
};
use serde::{Deserialize, Serialize};

use crate::program::{ProgramError, run_with_log};

const TIME_FOR_HOOK: Duration = Duration::from_secs(120);

/// Hooks written for `wg-quick` rely on these.
const PREPARATION: &str = r#"set -eo pipefail
shopt -s extglob
cmd() { echo "[#] $*" >&2; "$@"; }
"#;

/// A hook as it was when its tunnel started, whatever was saved since.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hook {
    script: String,
    variables: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct PreparedHooks {
    pub pre_up: Hook,
    pub post_up: Hook,
    pub pre_down: Hook,
    pub post_down: Hook,
}

impl PreparedHooks {
    pub fn new(
        hooks: &Hooks,
        interface: &Interface,
        options: ConfigOptions,
        config: &Path,
    ) -> Self {
        let name = interface.name.as_str();
        let variables = [
            ("INTERFACE", name.to_owned()),
            ("CONFIG_FILE", config.to_string_lossy().into_owned()),
            ("TABLE", interface.routing_table.clone()),
        ];
        let variables = variables.map(|(name, value)| (name.to_owned(), value));
        let prepare = |hook: &str| Hook {
            script: expand_hook(hook, interface, options.ui_port).replace("%i", name),
            variables: variables.to_vec(),
        };
        // The panel may have another setting by the time these run.
        let prepare_down = |hook: &str| {
            let mut hook = prepare(hook);
            let is_off = (!options.ipv6).to_string();
            hook.variables.push(("DISABLE_IPV6".to_owned(), is_off));
            hook
        };
        Self {
            pre_up: prepare(&hooks.pre_up),
            post_up: prepare(&hooks.post_up),
            pre_down: prepare_down(&hooks.pre_down),
            post_down: prepare_down(&hooks.post_down),
        }
    }
}

impl Hook {
    pub fn is_empty(&self) -> bool {
        self.script.is_empty()
    }

    pub fn run(&self, is_unwanted: &AtomicBool) -> Result<(), ProgramError> {
        if self.is_empty() {
            return Ok(());
        }
        let mut command = Command::new("bash");
        command
            .arg("-c")
            .arg(format!("{PREPARATION}{}", self.script));
        command
            .env("LC_ALL", "C")
            .envs(self.variables.iter().cloned());
        run_with_log(command, TIME_FOR_HOOK, is_unwanted)
    }
}
