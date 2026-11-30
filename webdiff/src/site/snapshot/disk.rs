//! The file operations of a snapshot (f0013). A snapshot can come from an
//! other person, for example in a git repository, so no operation follows a
//! symbolic link, and a file name of a manifest must be a plain name.

use std::fs;
use std::path::Path;

/// The kind of the entry at `path`, with no link followed.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Entry {
    /// No entry.
    None,
    /// A regular file.
    File,
    /// A directory, a symbolic link, or an other entry.
    Other,
}

/// The kind of the entry at `path`, with no link followed.
pub(super) fn entry(path: &Path) -> Result<Entry, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_file() => Ok(Entry::File),
        Ok(_) => Ok(Entry::Other),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Entry::None),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// Writes `bytes` into the new file `path`. The write fails when an entry
/// is at `path`, also a symbolic link, so it never writes through a link.
pub(super) fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write as _;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    file.write_all(bytes)
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Writes `value` into the new file `path` as pretty JSON, with a final
/// newline.
pub(super) fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let mut json = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    json.push('\n');
    write_new(path, json.as_bytes())
}

/// The JSON value in `path`.
pub(super) fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = read_text(path)?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// The text of the regular file `path`. A symbolic link is an error, so a
/// snapshot from an other person cannot read a file outside it.
pub(super) fn read_text(path: &Path) -> Result<String, String> {
    match entry(path)? {
        Entry::File => {
            fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))
        }
        Entry::None => Err(format!("{}: no such file", path.display())),
        Entry::Other => Err(format!("{} is not a regular file", path.display())),
    }
}

/// `name` when it is a plain file name, so a manifest cannot name a file
/// outside the snapshot.
pub(super) fn plain_name(name: &str) -> Result<&str, String> {
    let plain = !name.is_empty()
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
        && name != "..";
    if plain {
        Ok(name)
    } else {
        Err(format!(
            "the manifest names the file `{name}`, which is not a plain file name"
        ))
    }
}

/// The bytes of the regular file `path`, for example a screenshot. A
/// symbolic link is an error, as for [`read_text`].
#[cfg(feature = "visual")]
pub(super) fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    match entry(path)? {
        Entry::File => fs::read(path).map_err(|error| format!("{}: {error}", path.display())),
        Entry::None => Err(format!("{}: no such file", path.display())),
        Entry::Other => Err(format!("{} is not a regular file", path.display())),
    }
}
