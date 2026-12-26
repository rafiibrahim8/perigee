//! Runs other programs for a limited time.

use std::{
    io::{self, Read, Write},
    os::unix::process::CommandExt,
    process::{Child, Command, ExitStatus, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread::{scope, sleep},
    time::{Duration, Instant},
};

use perigee_core::secret::Secret;
use rustix::process::{Pid, Signal, kill_process_group};
use thiserror::Error;

use crate::TunnelError;

const TIME_FOR_ANSWER: Duration = Duration::from_secs(30);
const SHORTEST_PAUSE: Duration = Duration::from_millis(1);
const LONGEST_PAUSE: Duration = Duration::from_millis(50);

#[derive(Debug, Error)]
pub enum ProgramError {
    #[error("{program} could not run: {cause}")]
    CouldNotRun { program: String, cause: io::Error },
    #[error("{program} was ended after {} seconds", limit.as_secs())]
    TookTooLong { program: String, limit: Duration },
    #[error("{program} was ended because the panel stops")]
    Unwanted { program: String },
    #[error("{program} failed: {complaint}")]
    Failed { program: String, complaint: String },
}

impl From<ProgramError> for TunnelError {
    fn from(error: ProgramError) -> Self {
        Self::Failed(error.to_string())
    }
}

/// What a program prints. It counts as secret, because some of it is.
pub fn output_of(command: Command, input: Option<&Secret>) -> Result<Secret, ProgramError> {
    output_unless(&AtomicBool::new(false), command, input)
}

/// Ends the program early as soon as `is_unwanted` is set.
pub fn output_unless(
    is_unwanted: &AtomicBool,
    mut command: Command,
    input: Option<&Secret>,
) -> Result<Secret, ProgramError> {
    let program = name_of(&command);
    let could_not_run = |cause| ProgramError::CouldNotRun {
        program: program.clone(),
        cause,
    };
    command
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = start(&mut command).map_err(could_not_run)?;
    let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let (status, answer, complaint) = scope(|scope| {
        // A program that ends early explains itself with its status.
        scope.spawn(move || {
            stdin
                .zip(input)
                .map(|(mut to, text)| to.write_all(text.expose().as_bytes()))
        });
        let answer = scope.spawn(move || read_all(stdout));
        let complaint = scope.spawn(move || read_all(stderr));
        let status = wait(&mut child, &program, TIME_FOR_ANSWER, is_unwanted);
        (status, answer.join(), complaint.join())
    });
    if !status?.success() {
        let complaint = complaint.ok().and_then(Result::ok).unwrap_or_default();
        return Err(ProgramError::Failed {
            program,
            complaint: complaint.trim().to_owned(),
        });
    }
    let answer = answer.unwrap_or_else(|_| Err(io::ErrorKind::Other.into()));
    answer.map(Secret::new).map_err(could_not_run)
}

/// Everything that a program prints goes to the log. It ends early as soon as
/// `is_unwanted` is set.
pub fn run_with_log(
    mut command: Command,
    limit: Duration,
    is_unwanted: &AtomicBool,
) -> Result<(), ProgramError> {
    let program = name_of(&command);
    command
        .stdin(Stdio::null())
        .stdout(io::stderr())
        .stderr(Stdio::inherit());
    let mut child = start(&mut command).map_err(|cause| ProgramError::CouldNotRun {
        program: program.clone(),
        cause,
    })?;
    let status = wait(&mut child, &program, limit, is_unwanted)?;
    if status.success() {
        Ok(())
    } else {
        let complaint = status.to_string();
        Err(ProgramError::Failed { program, complaint })
    }
}

/// In a group of its own, so that it can be ended with everything it started.
fn start(command: &mut Command) -> io::Result<Child> {
    command.process_group(0).spawn()
}

fn wait(
    child: &mut Child,
    program: &str,
    limit: Duration,
    is_unwanted: &AtomicBool,
) -> Result<ExitStatus, ProgramError> {
    let could_not_run = |cause| ProgramError::CouldNotRun {
        program: program.to_owned(),
        cause,
    };
    let started = Instant::now();
    let mut pause = SHORTEST_PAUSE;
    loop {
        if let Some(status) = child.try_wait().map_err(could_not_run)? {
            return Ok(status);
        }
        let is_too_late = started.elapsed() >= limit;
        if is_too_late || is_unwanted.load(Ordering::Relaxed) {
            let group = Pid::from_child(child);
            kill_process_group(group, Signal::KILL).map_err(|error| could_not_run(error.into()))?;
            child.wait().map_err(could_not_run)?;
            let program = program.to_owned();
            return Err(if is_too_late {
                ProgramError::TookTooLong { program, limit }
            } else {
                ProgramError::Unwanted { program }
            });
        }
        sleep(pause);
        pause = (pause * 2).min(LONGEST_PAUSE);
    }
}

fn read_all(source: Option<impl Read>) -> io::Result<String> {
    let mut text = String::new();
    source.map_or(Ok(0), |mut source| source.read_to_string(&mut text))?;
    Ok(text)
}

fn name_of(command: &Command) -> String {
    command.get_program().to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn large_input_and_output_do_not_block_each_other() {
        let input = Secret::new("line\n".repeat(200_000));
        let output = output_of(shell("cat"), Some(&input)).unwrap();
        assert_eq!(output, input);
    }

    #[test]
    fn a_failure_carries_the_complaint_but_not_the_answer() {
        let error = output_of(shell("echo secret; echo reason >&2; exit 3"), None).unwrap_err();
        assert_eq!(error.to_string(), "sh failed: reason");
    }

    #[test]
    fn a_program_that_ignores_its_input_still_answers() {
        let input = Secret::new("line\n".repeat(200_000));
        let output = output_of(shell("echo done"), Some(&input)).unwrap();
        assert_eq!(output.expose(), "done\n");
    }

    #[test]
    fn a_slow_program_is_ended_with_everything_it_started() {
        let folder = tempfile::tempdir().unwrap();
        let mark = folder.path().join("mark");
        let script = format!("(sleep 1; touch {}) & sleep 60", mark.display());
        let started = Instant::now();
        let error = run_with_log(
            shell(&script),
            Duration::from_millis(100),
            &AtomicBool::new(false),
        )
        .unwrap_err();
        assert!(matches!(error, ProgramError::TookTooLong { .. }));
        assert!(started.elapsed() < Duration::from_secs(1));
        sleep(Duration::from_millis(1500));
        assert!(!mark.exists());
    }

    #[test]
    fn a_missing_program_is_named() {
        let error = output_of(Command::new("no-such-program"), None).unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with("no-such-program could not run")
        );
    }
}
