use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::{Error, ErrorKind, Result};

const TIMEOUT: Duration = Duration::from_secs(30);
/// Stopping Git halfway through a change is worse than waiting.
const CHANGE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const MAX_OUTPUT: u64 = 32 * 1024 * 1024;

/// Variables that would point Git at a different repository than the one requested.
const REDIRECTING_VARIABLES: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct GitVersion {
    pub major: u32,
    pub minor: u32,
}

impl GitVersion {
    /// The first version whose `merge-tree` can predict conflicts without touching files.
    pub const MINIMUM: Self = Self {
        major: 2,
        minor: 38,
    };

    fn parse(text: &str) -> Option<Self> {
        let mut numbers = text.trim().strip_prefix("git version ")?.split('.');
        Some(Self {
            major: numbers.next()?.parse().ok()?,
            minor: numbers.next()?.parse().ok()?,
        })
    }
}

/// Less common ways to run a command.
#[derive(Default)]
pub(crate) struct Extra<'a> {
    /// Use this index file, leaving the real one alone.
    pub index: Option<&'a Path>,
    pub input: Option<&'a str>,
    pub variables: &'a [(&'a str, &'a str)],
}

pub(crate) struct Output {
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: String,
}

/// Runs the installed Git program.
///
/// Arguments are passed as a list and never through a shell. Callers must still stop
/// user input from being read as an option.
#[derive(Debug, Clone)]
pub struct Git {
    program: PathBuf,
    version: GitVersion,
    timeout: Duration,
    max_output: u64,
}

impl Git {
    /// Finds Git and checks that it is recent enough.
    pub fn locate() -> Result<Self> {
        let mut git = Self {
            program: "git".into(),
            version: GitVersion::MINIMUM,
            timeout: TIMEOUT,
            max_output: MAX_OUTPUT,
        };
        let output = git.run(Path::new("."), &["--version"])?;
        // Without Apple's developer tools, macOS has a `git` that only prints a notice.
        let version = GitVersion::parse(&output.stdout).ok_or_else(|| {
            Error::new(
                ErrorKind::GitMissing,
                "Git is not ready to use on this computer.",
            )
            .with_detail(&output.stderr)
        })?;
        if version < GitVersion::MINIMUM {
            return Err(Error::new(
                ErrorKind::GitTooOld,
                format!(
                    "This computer has Git {}.{}. Version {}.{} or newer is needed.",
                    version.major,
                    version.minor,
                    GitVersion::MINIMUM.major,
                    GitVersion::MINIMUM.minor
                ),
            ));
        }
        git.version = version;
        // Apple's `git` only looks up the real one, which more than doubles the time each
        // command takes.
        if cfg!(target_os = "macos") {
            let direct = Path::new(&git.read(Path::new("."), &["--exec-path"])?).join("git");
            if direct.is_file() {
                git.program = direct;
            }
        }
        Ok(git)
    }

    pub fn version(&self) -> GitVersion {
        self.version
    }

    /// Runs Git and returns its output whether or not it succeeded.
    pub(crate) fn run(&self, folder: &Path, args: &[&str]) -> Result<Output> {
        self.run_with(folder, args, &Extra::default())
    }

    pub(crate) fn run_with(&self, folder: &Path, args: &[&str], extra: &Extra) -> Result<Output> {
        let mut command = Command::new(&self.program);
        command
            // A repository's own settings may name a program for this; never run it.
            .args(["-c", "core.fsmonitor=false"])
            .args(args)
            .current_dir(folder)
            .env("LC_ALL", "C")
            .env("GIT_TERMINAL_PROMPT", "0")
            // Reading status must not take locks that an agent working here needs.
            .env("GIT_OPTIONAL_LOCKS", "0")
            .stdin(if extra.input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for variable in REDIRECTING_VARIABLES {
            command.env_remove(variable);
        }
        if let Some(index) = extra.index {
            command
                .env("GIT_INDEX_FILE", index)
                // Snapshots are the app's own, so they need no name from the person.
                .envs([
                    ("GIT_AUTHOR_NAME", "Branchboard"),
                    ("GIT_COMMITTER_NAME", "Branchboard"),
                ])
                .envs([
                    ("GIT_AUTHOR_EMAIL", "app@localhost"),
                    ("GIT_COMMITTER_EMAIL", "app@localhost"),
                ]);
        }
        command.envs(extra.variables.iter().copied());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = command.spawn().map_err(|error| {
            if folder.is_dir() {
                Error::new(ErrorKind::GitMissing, "Git was not found on this computer.")
            } else {
                Error::new(
                    ErrorKind::FolderUnavailable,
                    "That folder could not be opened.",
                )
            }
            .with_detail(&error.to_string())
        })?;
        if let (Some(mut stdin), Some(input)) = (child.stdin.take(), extra.input) {
            let input = input.to_owned();
            // On its own thread, because Git may answer before it has read everything.
            // If Git stops early, its own error explains why.
            thread::spawn(move || stdin.write_all(input.as_bytes()));
        }
        self.collect(child)
    }

    /// Runs Git and returns its trimmed output, or an error if it did not succeed.
    pub(crate) fn read(&self, folder: &Path, args: &[&str]) -> Result<String> {
        self.read_with(folder, args, &Extra::default())
    }

    pub(crate) fn read_with(&self, folder: &Path, args: &[&str], extra: &Extra) -> Result<String> {
        let output = self.run_with(folder, args, extra)?;
        if output.status.success() {
            Ok(output.stdout.trim_end_matches(['\r', '\n']).to_owned())
        } else {
            Err(
                Error::new(ErrorKind::GitFailed, "Git could not complete this step.")
                    .with_detail(&output.stderr),
            )
        }
    }

    /// Like [`Git::read`], for commands that change something.
    pub(crate) fn change(&self, folder: &Path, args: &[&str]) -> Result<String> {
        self.change_with(folder, args, &Extra::default())
    }

    pub(crate) fn change_with(
        &self,
        folder: &Path,
        args: &[&str],
        extra: &Extra,
    ) -> Result<String> {
        Self {
            timeout: CHANGE_TIMEOUT,
            ..self.clone()
        }
        .read_with(folder, args, extra)
    }

    fn collect(&self, mut child: Child) -> Result<Output> {
        let deadline = Instant::now() + self.timeout;
        let stdout = self.read_in_background(child.stdout.take());
        let stderr = self.read_in_background(child.stderr.take());

        let result = (|| {
            let stdout = self.wait_for(&stdout, deadline)?;
            let stderr = self.wait_for(&stderr, deadline)?;
            loop {
                if let Some(status) = child.try_wait().map_err(read_failure)? {
                    return Ok(Output {
                        status,
                        stdout,
                        stderr,
                    });
                }
                if Instant::now() >= deadline {
                    return Err(timed_out());
                }
                thread::sleep(Duration::from_millis(2));
            }
        })();
        if result.is_err() {
            // It may have finished in the meantime, so failing to stop it is fine.
            let _ = child.kill();
            let _ = child.wait();
        }
        result
    }

    /// Reads on its own thread, so that a full pipe cannot block Git forever.
    fn read_in_background(
        &self,
        stream: Option<impl Read + Send + 'static>,
    ) -> mpsc::Receiver<std::io::Result<Vec<u8>>> {
        let (sender, receiver) = mpsc::channel();
        let limit = self.max_output + 1;
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let result = match stream {
                Some(stream) => stream.take(limit).read_to_end(&mut bytes).map(|_| bytes),
                None => Ok(bytes),
            };
            // The receiver is gone if we already gave up on this command.
            let _ = sender.send(result);
        });
        receiver
    }

    fn wait_for(
        &self,
        stream: &mpsc::Receiver<std::io::Result<Vec<u8>>>,
        deadline: Instant,
    ) -> Result<String> {
        let bytes = stream
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| timed_out())?
            .map_err(read_failure)?;
        if bytes.len() as u64 > self.max_output {
            return Err(Error::new(
                ErrorKind::OutputTooLarge,
                "There is too much here to show at once.",
            ));
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

fn timed_out() -> Error {
    Error::new(
        ErrorKind::TimedOut,
        "Git took too long to answer, so it was stopped.",
    )
}

fn read_failure(error: std::io::Error) -> Error {
    Error::new(ErrorKind::GitFailed, "Git's answer could not be read.")
        .with_detail(&error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_version_text_from_each_platform() {
        for (text, major, minor) in [
            ("git version 2.39.5 (Apple Git-154)\n", 2, 39),
            ("git version 2.47.1.windows.2\n", 2, 47),
            ("git version 3.0.0\n", 3, 0),
        ] {
            assert_eq!(GitVersion::parse(text), Some(GitVersion { major, minor }));
        }
        assert_eq!(GitVersion::parse("xcode-select: note: no tools"), None);
    }

    #[test]
    fn stops_a_command_that_takes_too_long() {
        let git = Git {
            timeout: Duration::ZERO,
            ..Git::locate().unwrap()
        };
        let error = git.run(Path::new("."), &["--version"]).err().unwrap();
        assert_eq!(error.kind, ErrorKind::TimedOut);
    }

    #[test]
    fn refuses_output_over_the_limit() {
        let git = Git {
            max_output: 4,
            ..Git::locate().unwrap()
        };
        let error = git.run(Path::new("."), &["--version"]).err().unwrap();
        assert_eq!(error.kind, ErrorKind::OutputTooLarge);
    }
}
