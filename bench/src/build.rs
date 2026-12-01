//! The build of the CLI for its benchmarks: `cargo build` with a profile and
//! a target, and the path of the binary that cargo gives (f0028).
//!
//! Cargo writes the path of each binary into its JSON messages, so the
//! benchmark does not guess the layout of the target directory. That layout
//! changes with `--target`, with `CARGO_BUILD_TARGET`, with the profile, and
//! with the file extension of the target.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The profile of a build with no `--profile`.
pub const DEFAULT_PROFILE: &str = "release";

/// The build of the CLI: the profile, and the target triple or `None` for
/// the target of the cargo settings, usually the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Build {
    /// The cargo profile, for example `release`, or `dist` for the profile of
    /// the released binaries.
    pub profile: String,
    /// The target triple, for example `x86_64-unknown-linux-musl`.
    pub target: Option<String>,
}

impl Default for Build {
    fn default() -> Self {
        Self {
            profile: DEFAULT_PROFILE.to_owned(),
            target: None,
        }
    }
}

impl Build {
    /// The arguments of `cargo` for this build of the CLI, with the JSON
    /// messages that name the binary.
    pub fn args(&self) -> Vec<String> {
        let mut args: Vec<String> = [
            "build",
            "--locked",
            "-p",
            "webdiff_cli",
            "--message-format=json-render-diagnostics",
        ]
        .map(str::to_owned)
        .to_vec();
        args.extend(["--profile".to_owned(), self.profile.clone()]);
        if let Some(target) = &self.target {
            args.extend(["--target".to_owned(), target.clone()]);
        }
        args
    }

    /// The part of the name of a result file for this build, for example
    /// `-dist-x86_64-unknown-linux-musl`, or an empty text for the default
    /// build. Then two builds do not write the same default file.
    pub fn suffix(&self) -> String {
        let mut suffix = String::new();
        if self.profile != DEFAULT_PROFILE {
            suffix.push('-');
            suffix.push_str(&self.profile);
        }
        if let Some(target) = &self.target {
            suffix.push('-');
            suffix.push_str(target);
        }
        suffix
    }

    /// Builds the CLI with `cargo` in `workspace`, and gives the path of the
    /// binary `webdiff`.
    ///
    /// # Errors
    ///
    /// Returns a message when cargo does not start, when the build fails, or
    /// when its messages name no binary `webdiff`.
    pub fn run(&self, cargo: &str, workspace: &Path) -> Result<PathBuf, String> {
        let output = Command::new(cargo)
            .args(self.args())
            .current_dir(workspace)
            // The diagnostics go to the terminal, and the JSON messages to
            // this process.
            .stderr(Stdio::inherit())
            .output()
            .map_err(|error| format!("cargo build cannot start: {error}"))?;
        if !output.status.success() {
            return Err(format!("cargo build of the CLI failed: {}", output.status));
        }
        executable(&String::from_utf8_lossy(&output.stdout))
            .ok_or_else(|| "the messages of cargo build name no binary webdiff".to_owned())
    }
}

/// The path of the binary `webdiff` in the JSON messages `messages` of
/// `cargo build`, one message on each line, or `None`.
fn executable(messages: &str) -> Option<PathBuf> {
    messages
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["reason"] == "compiler-artifact")
        .filter(|message| message["target"]["name"] == "webdiff")
        .find_map(|message| message["executable"].as_str().map(PathBuf::from))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arguments_name_the_profile_and_the_target() {
        let args = Build::default().args();
        assert!(args.ends_with(&["--profile".to_owned(), "release".to_owned()]));

        let musl = Build {
            profile: "dist".to_owned(),
            target: Some("x86_64-unknown-linux-musl".to_owned()),
        };
        assert!(musl.args().ends_with(&[
            "--profile".to_owned(),
            "dist".to_owned(),
            "--target".to_owned(),
            "x86_64-unknown-linux-musl".to_owned(),
        ]));
        assert_eq!(musl.suffix(), "-dist-x86_64-unknown-linux-musl");
        assert_eq!(Build::default().suffix(), "");
    }

    #[test]
    fn the_messages_of_cargo_name_the_binary() {
        let messages = r#"{"reason":"compiler-artifact","target":{"name":"webdiff","kind":["lib"]},"executable":null}
{"reason":"compiler-artifact","target":{"name":"webdiff","kind":["bin"]},"executable":"/w/target/x86_64-unknown-linux-musl/dist/webdiff"}
{"reason":"build-finished","success":true}"#;

        assert_eq!(
            executable(messages),
            Some(PathBuf::from(
                "/w/target/x86_64-unknown-linux-musl/dist/webdiff"
            ))
        );
        assert_eq!(executable(r#"{"reason":"build-finished"}"#), None);
    }
}
