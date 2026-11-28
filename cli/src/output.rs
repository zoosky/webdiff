//! The output of the commands on stdout.

use std::io::{self, Write as _};

/// Writes `text` to stdout, and flushes it.
///
/// A closed stdout is not an error, for example in `webdiff site ... | head`.
/// The program then ends normally.
///
/// # Errors
///
/// Returns a message for the user when an other write error occurs, for
/// example a full disk.
pub fn write_stdout(text: &str) -> Result<(), String> {
    let mut stdout = io::stdout().lock();
    match stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result.map_err(|error| format!("The result cannot be written: {error}")),
    }
}
