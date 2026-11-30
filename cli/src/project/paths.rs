//! The paths of the project file (f0007): an `output` path, and the source
//! of the redirect check, with the limits that keep them in the directory of
//! the file.

use std::path::{Path, PathBuf};

use super::reader::{Node, Reader};

/// An `output` path of the file: a relative path with no `..`, and with no
/// part that starts with `.`. The file can come from an other person, so it
/// cannot write the report over an other file of the user, for example
/// `~/.ssh/authorized_keys`, or over a git hook in `.git/hooks/`, which git
/// runs. [`super::load`] puts the path in the directory of the project file, and
/// [`super::Project::check_output`] checks its real directory before the write.
pub(super) fn read_output(reader: &Reader<'_>, node: &Node<'_>) -> Result<PathBuf, String> {
    let path = PathBuf::from(reader.string(node)?);
    if !safe_path(&path) {
        return Err(reader.error(
            &node.path,
            &format!(
                "`{}` must be a relative path in the directory of the project file, with no `..`, no part that starts with `.`, and no `~` or `:`",
                Reader::name(&node.path)
            ),
        ));
    }
    Ok(path)
}

/// True for a relative path with no `..`, with no part that starts with
/// `.`, and with no `~` or `:`. `~` and `:` also stop a Windows short name,
/// for example `GIT~1` for `.git`, and an NTFS alternate data stream,
/// `name:stream`.
fn safe_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path.components().all(|part| match part {
            std::path::Component::Normal(name) => {
                let name = name.to_string_lossy();
                !name.starts_with('.') && !name.contains(['~', ':'])
            }
            std::path::Component::CurDir => true,
            _ => false,
        })
}

/// The `redirects.from` of the file: an `http` or `https` URL, or a path
/// with the limits of an `output` (see [`read_output`]). A source file is
/// printed in an error message, so the file cannot name a file of the user
/// outside its directory, for example `/proc/self/environ`. [`super::load`] puts
/// the path in the directory of the project file.
pub(super) fn read_from(reader: &Reader<'_>, node: &Node<'_>) -> Result<String, String> {
    let text = reader.string(node)?;
    if webdiff::url::Url::parse(text).is_ok_and(|url| matches!(url.scheme(), "http" | "https")) {
        return Ok(text.to_owned());
    }
    // A snapshot (f0013): its directory has the limits of an output path.
    if let Some(dir) = text.strip_prefix("snapshot:") {
        if !safe_path(Path::new(dir)) {
            return Err(reader.error(
                &node.path,
                &format!(
                    "`{}` must be snapshot: with a relative path in the directory of the project file, with no `..`, no part that starts with `.`, and no `~` or `:`",
                    Reader::name(&node.path)
                ),
            ));
        }
        return Ok(text.to_owned());
    }
    read_output(reader, node).map(|path| path.display().to_string())
}
