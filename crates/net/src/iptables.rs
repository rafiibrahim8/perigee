//! Asks and tells the firewall of this computer.

use std::process::Command;

use perigee_core::{address::Family, secret::Secret};

use crate::{
    TunnelError,
    program::{ProgramError, output_of},
};

const SECONDS_TO_WAIT_FOR_OTHERS: &str = "5";

/// All rules of a table, in the words of `iptables`.
pub fn read(family: Family, table: &str) -> Result<Vec<String>, TunnelError> {
    let mut command = Command::new(program(family));
    command.args(["-w", SECONDS_TO_WAIT_FOR_OTHERS, "-t", table, "-S"]);
    let rules = output_of(command, None)?;
    Ok(rules.expose().lines().map(str::to_owned).collect())
}

/// Makes all changes to a table, or none.
pub fn replace(family: Family, table: &str, changes: &str) -> Result<(), ProgramError> {
    let mut command = Command::new(format!("{}-restore", program(family)));
    command.args(["-w", SECONDS_TO_WAIT_FOR_OTHERS, "--noflush"]);
    let changes = Secret::new(format!("*{table}\n{changes}COMMIT\n"));
    output_of(command, Some(&changes)).map(drop)
}

fn program(family: Family) -> &'static str {
    match family {
        Family::V4 => "iptables",
        Family::V6 => "ip6tables",
    }
}
