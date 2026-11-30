//! The images of the visual check of `webdiff site` (f0012): the directory
//! of `--visual-diff`, the images of each changed page pair in it, and the
//! links of the HTML report to them.

use std::fs;
use std::path::{Component, Path};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use webdiff::site::Report;

/// The characters of a path segment that a link keeps as they are: the
/// unreserved characters of RFC 3986. Each other character is
/// percent-encoded.
const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Makes the directory `dir` of `--visual-diff`, before the comparison, so a
/// directory that cannot be made stops the command before a long crawl.
///
/// # Errors
///
/// Returns a message for the user when `dir` is a file or a symbolic link,
/// or cannot be made.
pub fn prepare(dir: &Path) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(dir)
        && !meta.is_dir()
    {
        return Err(format!(
            "--visual-diff {} is not a directory. Give a new or an existing directory.",
            dir.display()
        ));
    }
    fs::create_dir_all(dir).map_err(|error| format!("--visual-diff {}: {error}", dir.display()))
}

/// Writes the images of each changed page pair of `report` into `dir`:
/// `NAME-old.png`, `NAME-new.png`, and `NAME-diff.png`. An image replaces a
/// file with its name, but not a symbolic link. It gives the number of
/// written pairs.
///
/// # Errors
///
/// Returns a message for the user when an image cannot be written.
pub fn write_images(dir: &Path, report: &Report) -> Result<usize, String> {
    let Some(visual) = report.visual() else {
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
/// and a final `/`. For example `visual/` or `../images/visual/`.
///
/// # Errors
///
/// Returns a message for the user when a path cannot be resolved.
pub fn link_base(dir: &Path, output: Option<&Path>) -> Result<String, String> {
    let resolve = |path: &Path| {
        fs::canonicalize(path).map_err(|error| format!("{}: {error}", path.display()))
    };
    let target = resolve(dir)?;
    let from = match output.and_then(Path::parent) {
        Some(parent) if !parent.as_os_str().is_empty() => resolve(parent)?,
        _ => resolve(Path::new("."))?,
    };
    Ok(relative(&from, &target))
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
    fn the_link_base_of_a_report_on_stdout_starts_at_the_working_directory() {
        let dir = tempfile::tempdir().unwrap();
        let images = dir.path().join("visual");
        prepare(&images).unwrap();
        let report = dir.path().join("report.html");
        assert_eq!(link_base(&images, Some(&report)).unwrap(), "visual/");
        let file = dir.path().join("file");
        fs::write(&file, "").unwrap();
        assert!(prepare(&file).unwrap_err().contains("not a directory"));
    }
}
