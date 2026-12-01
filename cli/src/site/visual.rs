//! The images of the visual check of `webdiff site` (f0012): the directory
//! of `--visual-diff`, the images of each changed page pair in it, and the
//! links of the HTML report to them.

use std::fs;
use std::path::{Component, Path, PathBuf};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use webdiff::site::visual::VisualResults;

/// The characters of a path segment that a link keeps as they are: the
/// unreserved characters of RFC 3986. Each other character is
/// percent-encoded.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Checks the directory `dir` of `--visual-diff` before the comparison: it
/// must be a directory or not exist. [`write_images`] makes it after the
/// comparison, so a command that stops early leaves no new directory.
///
/// # Errors
///
/// Returns a message for the user when `dir` is a file or a symbolic link.
pub fn check(dir: &Path) -> Result<(), String> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if !meta.is_dir() => Err(format!(
            "The directory of the images {} (--visual-diff or `screenshots.diff`) is not a directory. Give a new or an existing directory.",
            dir.display()
        )),
        _ => Ok(()),
    }
}

/// Writes the images of each changed page pair of `results` into `dir`,
/// which it makes: `NAME-old.png`, `NAME-new.png`, and `NAME-diff.png`. An
/// image replaces a file with its name, but not a symbolic link. It gives
/// the number of written pairs. `webdiff site` and `webdiff page` (f0020)
/// use it.
///
/// # Errors
///
/// Returns a message for the user when `dir` or an image cannot be written.
pub fn write_images(dir: &Path, results: Option<&VisualResults>) -> Result<usize, String> {
    check(dir)?;
    fs::create_dir_all(dir).map_err(|error| {
        format!(
            "The directory of the images {} (--visual-diff or `screenshots.diff`): {error}",
            dir.display()
        )
    })?;
    let Some(visual) = results else {
        return Ok(0);
    };
    let mut written = 0;
    for pair in &visual.pairs {
        let Some(images) = &pair.images else {
            continue;
        };
        for (suffix, bytes) in [
            ("old", &images.old),
            ("new", &images.new),
            ("diff", &images.diff),
        ] {
            let path = dir.join(format!("{}-{suffix}.png", pair.name));
            if fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
                return Err(format!(
                    "{} is a symbolic link. webdiff does not write through it.",
                    path.display()
                ));
            }
            fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
        }
        written += 1;
    }
    Ok(written)
}

/// The start of the links of the HTML report to the images in `dir`: the
/// path from the directory of the report file `output` (or the working
/// directory for stdout) to `dir`, with `/` and percent-encoded segments,
/// and a final `/`. For example `visual/`, `../images/visual/`, or `./`.
///
/// A browser resolves a link from the path of the report as it is, also
/// through a symbolic link. So the paths are absolute, with `.` and `..`
/// resolved as text, not with the links of the file system.
///
/// # Errors
///
/// Returns a message for the user when the working directory is not known.
pub fn link_base(dir: &Path, output: Option<&Path>) -> Result<String, String> {
    let absolute = |path: &Path| {
        std::path::absolute(path)
            .map(|path| lexical(&path))
            .map_err(|error| format!("{}: {error}", path.display()))
    };
    let target = absolute(dir)?;
    let from = match output.and_then(Path::parent) {
        Some(parent) if !parent.as_os_str().is_empty() => absolute(parent)?,
        _ => absolute(Path::new("."))?,
    };
    let link = relative(&from, &target);
    Ok(if link.is_empty() {
        "./".to_owned()
    } else {
        link
    })
}

/// `path` with each `.` removed, and each `..` applied to the name before
/// it, as a browser resolves a URL path.
fn lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The link from the directory `from` to the directory `to`, both absolute.
fn relative(from: &Path, to: &Path) -> String {
    let names = |path: &Path| -> Vec<String> {
        path.components()
            .filter_map(|component| match component {
                Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect()
    };
    let (from, to) = (names(from), names(to));
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut link = String::new();
    for _ in common..from.len() {
        link.push_str("../");
    }
    for name in &to[common..] {
        link.push_str(&utf8_percent_encode(name, SEGMENT).to_string());
        link.push('/');
    }
    link
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_goes_from_the_report_to_the_images() {
        assert_eq!(
            relative(
                Path::new("/work/reports"),
                Path::new("/work/reports/visual")
            ),
            "visual/"
        );
        assert_eq!(
            relative(Path::new("/work/reports"), Path::new("/work/images/visual")),
            "../images/visual/"
        );
        assert_eq!(relative(Path::new("/work"), Path::new("/work")), "");
        assert_eq!(
            relative(Path::new("/work"), Path::new("/work/a b#c")),
            "a%20b%23c/"
        );
    }

    #[test]
    fn the_link_base_keeps_a_symbolic_link_and_is_never_empty() {
        let dir = tempfile::tempdir().unwrap();
        let images = dir.path().join("visual");
        let report = dir.path().join("report.html");
        assert_eq!(link_base(&images, Some(&report)).unwrap(), "visual/");
        assert_eq!(link_base(dir.path(), Some(&report)).unwrap(), "./");
        // `link` is a symbolic link to `/data/reports`. A browser opens
        // `/home/u/link/report.html`, so the link goes from `/home/u/link`.
        assert_eq!(
            link_base(
                Path::new("/home/u/visual"),
                Some(Path::new("/home/u/link/./report.html"))
            )
            .unwrap(),
            "../visual/"
        );
        assert_eq!(lexical(Path::new("/a/b/../c/./d")), PathBuf::from("/a/c/d"));
    }

    #[test]
    fn a_file_is_not_a_directory_of_the_images() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        fs::write(&file, "").unwrap();
        assert!(check(&file).unwrap_err().contains("not a directory"));
        assert!(check(&dir.path().join("new")).is_ok());
    }
}
