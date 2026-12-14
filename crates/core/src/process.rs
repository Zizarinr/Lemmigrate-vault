//! Thin indirection over [`std::process::Command`].
//!
//! Every external tool Lemmigrate drives (`winget`, `netsh`, `reg`, `net`,
//! `powershell.exe`) goes through [`CommandRunner`]. Production code uses
//! [`SystemRunner`]; tests swap in a scripted fake so command construction and
//! output parsing can be verified without mutating a real Windows host.

use std::ffi::OsString;
use std::process::Command;

use crate::error::{Error, Result};

/// What an external command left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
    /// The program that produced this output, for error messages.
    pub program: String,
    /// Exit code, or `None` when the process was killed by a signal.
    pub status: Option<i32>,
    /// Captured standard output (UTF-8 lossy).
    pub stdout: String,
    /// Captured standard error (UTF-8 lossy).
    pub stderr: String,
}

impl CommandOutput {
    /// Returns `true` when the command exited with code `0`.
    #[must_use]
    pub fn success(&self) -> bool {
        self.status == Some(0)
    }

    /// Turns a non-zero exit into an [`Error::CommandFailed`] carrying the tool's
    /// first diagnostic line.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CommandFailed`] if `self.status` is anything other than
    /// `Some(0)`.
    pub fn ensure_success(&self) -> Result<&Self> {
        if self.success() {
            return Ok(self);
        }

        Err(Error::CommandFailed {
            program: self.program.clone(),
            status: self.status,
            detail: self.failure_detail(),
        })
    }

    /// First meaningful line of output, preferring stderr, for error context.
    fn failure_detail(&self) -> String {
        [&self.stderr, &self.stdout]
            .into_iter()
            .flat_map(|stream| stream.lines())
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(|line| format!(": {line}"))
            .unwrap_or_default()
    }
}

/// Runs an external command and collects its output.
pub trait CommandRunner {
    /// Runs `program` with `args`, waiting for it to finish.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CommandLaunch`] only when the process could not be
    /// spawned at all; a non-zero exit code is reported via [`CommandOutput::status`].
    fn run(&self, program: &str, args: &[OsString]) -> Result<CommandOutput>;
}

/// Windows process creation flag suppressing transient console windows when a
/// GUI-subsystem parent (`lemmigrate-gui.exe`) spawns console tools (`cmd`,
/// `net`, `winget`, `netsh`, `reg`, `powershell.exe`).
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Runs commands for real via [`std::process::Command`].
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemRunner;

impl CommandRunner for SystemRunner {
    fn run(&self, program: &str, args: &[OsString]) -> Result<CommandOutput> {
        let mut command = Command::new(program);
        command.args(args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            command.creation_flags(CREATE_NO_WINDOW);
        }

        let output = command.output().map_err(|source| Error::CommandLaunch {
            program: program.to_string(),
            source,
        })?;

        Ok(CommandOutput {
            program: program.to_string(),
            status: output.status.code(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

#[cfg(test)]
pub(crate) mod testing {
    //! A scripted [`CommandRunner`] for unit tests.

    use super::*;

    use std::cell::RefCell;
    use std::collections::VecDeque;

    /// One invocation as seen by [`FakeRunner`].
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) struct RecordedCall {
        pub program: String,
        pub args: Vec<String>,
    }

    impl RecordedCall {
        /// Renders the call as a single shell-ish line for easy assertions.
        pub fn command_line(&self) -> String {
            let mut line = self.program.clone();
            for arg in &self.args {
                line.push(' ');
                line.push_str(arg);
            }
            line
        }
    }

    /// Emulates artifacts the real command writes, e.g. the file produced by
    /// `winget export -o <path>`. Receives the arguments as passed.
    type Effect = Box<dyn Fn(&[OsString])>;

    /// A scripted response, plus the side effect the real tool would have had.
    struct QueuedRun {
        output: CommandOutput,
        effect: Option<Effect>,
    }

    /// Replays queued outputs and records every call it receives.
    ///
    /// When the queue runs dry it keeps answering with an empty success, so a
    /// test only has to script the responses it actually cares about.
    #[derive(Default)]
    pub(crate) struct FakeRunner {
        queued: RefCell<VecDeque<QueuedRun>>,
        calls: RefCell<Vec<RecordedCall>>,
    }

    impl FakeRunner {
        pub fn new() -> Self {
            Self::default()
        }

        /// Queues a successful run that writes `stdout`.
        #[must_use]
        pub fn ok(self, stdout: &str) -> Self {
            self.queue(Some(0), stdout, "", None)
        }

        /// Queues a successful run that also performs a side effect, the way a
        /// real `winget export` or `netsh wlan export` writes files.
        #[must_use]
        pub fn ok_writing(self, stdout: &str, effect: impl Fn(&[OsString]) + 'static) -> Self {
            self.queue(Some(0), stdout, "", Some(Box::new(effect)))
        }

        /// Queues a failed run.
        #[must_use]
        pub fn fail(self, code: i32, stderr: &str) -> Self {
            self.queue(Some(code), "", stderr, None)
        }

        fn queue(
            self,
            status: Option<i32>,
            stdout: &str,
            stderr: &str,
            effect: Option<Effect>,
        ) -> Self {
            self.queued.borrow_mut().push_back(QueuedRun {
                output: CommandOutput {
                    program: String::new(),
                    status,
                    stdout: stdout.to_string(),
                    stderr: stderr.to_string(),
                },
                effect,
            });
            self
        }

        pub fn calls(&self) -> Vec<RecordedCall> {
            self.calls.borrow().clone()
        }

        /// Every call rendered as `program arg arg ...`.
        pub fn command_lines(&self) -> Vec<String> {
            self.calls()
                .iter()
                .map(RecordedCall::command_line)
                .collect()
        }
    }

    impl CommandRunner for FakeRunner {
        fn run(&self, program: &str, args: &[OsString]) -> Result<CommandOutput> {
            self.calls.borrow_mut().push(RecordedCall {
                program: program.to_string(),
                args: args
                    .iter()
                    .map(|arg| arg.to_string_lossy().into_owned())
                    .collect(),
            });

            // Pop before running the effect so a re-entrant effect cannot see
            // a borrowed queue.
            let queued = self.queued.borrow_mut().pop_front();

            let Some(queued) = queued else {
                return Ok(CommandOutput {
                    program: program.to_string(),
                    status: Some(0),
                    stdout: String::new(),
                    stderr: String::new(),
                });
            };

            if let Some(effect) = &queued.effect {
                effect(args);
            }

            Ok(CommandOutput {
                program: program.to_string(),
                ..queued.output
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::FakeRunner;
    use super::*;

    fn output(status: Option<i32>, stdout: &str, stderr: &str) -> CommandOutput {
        CommandOutput {
            program: "winget".to_string(),
            status,
            stdout: stdout.to_string(),
            stderr: stderr.to_string(),
        }
    }

    #[test]
    fn zero_exit_is_success() {
        assert!(output(Some(0), "", "").success());
        assert!(output(Some(0), "", "").ensure_success().is_ok());
    }

    #[test]
    fn non_zero_exit_reports_code_and_stderr() {
        let error = output(Some(2), "", "no installed package found")
            .ensure_success()
            .unwrap_err()
            .to_string();

        assert!(error.contains("winget"), "unexpected error: {error}");
        assert!(error.contains("status 2"), "unexpected error: {error}");
        assert!(
            error.contains("no installed package found"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn failure_detail_falls_back_to_stdout() {
        let error = output(Some(1), "\n  something broke\nmore\n", "   \n")
            .ensure_success()
            .unwrap_err()
            .to_string();

        assert!(
            error.contains("something broke"),
            "unexpected error: {error}"
        );
        assert!(
            !error.contains("more"),
            "should only use the first line: {error}"
        );
    }

    #[test]
    fn signal_termination_is_reported() {
        let error = output(None, "", "")
            .ensure_success()
            .unwrap_err()
            .to_string();

        assert!(
            error.contains("terminated by a signal"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn fake_runner_records_calls_and_replays_queue() {
        let runner = FakeRunner::new().ok("first").fail(3, "boom");

        let first = runner.run("winget", &[OsString::from("export")]).unwrap();
        let second = runner.run("netsh", &[OsString::from("wlan")]).unwrap();
        let third = runner.run("netsh", &[]).unwrap();

        assert_eq!(first.stdout, "first");
        assert_eq!(first.program, "winget");
        assert!(first.success());

        assert_eq!(second.status, Some(3));
        assert_eq!(second.stderr, "boom");

        // Queue is drained: further calls succeed with no output.
        assert!(third.success());
        assert_eq!(third.stdout, "");

        assert_eq!(
            runner.command_lines(),
            vec!["winget export", "netsh wlan", "netsh"]
        );
    }

    #[test]
    fn system_runner_captures_real_output() {
        // `cmd /c exit 7` is available on every Windows host and in CI.
        let runner = SystemRunner;
        let result = runner.run("cmd", &[OsString::from("/c"), OsString::from("exit 7")]);

        // Skip silently on non-Windows hosts, where `cmd` does not exist.
        if let Ok(output) = result {
            assert_eq!(output.status, Some(7));
            assert!(!output.success());
        }
    }

    #[test]
    fn launching_a_missing_program_is_an_error() {
        let err = SystemRunner
            .run("lemmigrate-does-not-exist", &[])
            .unwrap_err();

        assert!(matches!(err, Error::CommandLaunch { .. }));
        assert!(
            err.to_string().contains("lemmigrate-does-not-exist"),
            "unexpected: {err}"
        );
    }
}
