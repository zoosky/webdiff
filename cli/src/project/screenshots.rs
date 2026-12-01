//! The readers of the `screenshots` keys of the project file (f0026): the
//! `screenshots` section of the file, and the `screenshots` section of each
//! site.

use std::path::PathBuf;

use webdiff::visual::MAX_WIDTH;
use yqr::Value;

use super::paths::read_output;
use super::reader::{Node, Reader};
use super::sections::to_u32;

/// The `screenshots` section of the project file (f0026). It activates the
/// screenshots of `webdiff snapshot`, `webdiff site`, and `webdiff page`,
/// with these settings. A flag of the command line overrides a key, and
/// `--no-screenshots` overrides the section.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScreenshotsSection {
    /// The viewport widths, as `--widths`.
    pub widths: Option<Vec<u32>>,
    /// The elements to hide on each site, as `--hide`.
    pub hide: Vec<String>,
    /// The most pages of a snapshot, or the most page pairs of two live
    /// sites, as `--screenshot-limit`.
    pub limit: Option<u32>,
    /// The threshold of a visually changed pair, in percent, as
    /// `--visual-threshold`: the key `threshold_percent`. The name says the
    /// unit, because `content.threshold` is a share from 0 to 1.
    pub threshold: Option<f64>,
    /// The directory of the images of the changed pairs, as `--visual-diff`.
    /// The reader of the file makes it relative to the directory of the file.
    pub diff: Option<PathBuf>,
}

/// The `screenshots` section of the file. A width is from 1 to 3840, the
/// limit is 1 or more, and `threshold_percent` is from 0 to 100. A
/// value that is not valid is an error at its position in the file.
///
/// The section has no key for the Chrome executable: a project file can come
/// from an other person, and that key would run any program. `--chrome`
/// stays a flag of the command line.
pub(super) fn read_screenshots(
    reader: &Reader<'_>,
    node: &Node<'_>,
) -> Result<ScreenshotsSection, String> {
    let mut section = ScreenshotsSection::default();
    for (key, value) in reader.mapping(
        node,
        &["widths", "hide", "limit", "threshold_percent", "diff"],
    )? {
        match key {
            "widths" => {
                let mut widths = Vec::new();
                for item in reader.sequence(&value)? {
                    widths.push(to_u32(reader.number(&item, 1, i64::from(MAX_WIDTH))?));
                }
                if widths.is_empty() {
                    return Err(
                        reader.error(&value.path, "`screenshots.widths` needs one width or more")
                    );
                }
                section.widths = Some(widths);
            }
            "hide" => section.hide = reader.strings(&value)?,
            "limit" => {
                section.limit = Some(to_u32(reader.number(&value, 1, i64::from(u32::MAX))?));
            }
            "threshold_percent" => section.threshold = Some(percent(reader, &value)?),
            _ => section.diff = Some(read_output(reader, &value)?),
        }
    }
    Ok(section)
}

/// The `screenshots` section of a site: the elements to hide on that site,
/// `hide`. They join the `hide` of the `screenshots` section of the file.
pub(super) fn read_site_screenshots(
    reader: &Reader<'_>,
    node: &Node<'_>,
) -> Result<Vec<String>, String> {
    let mut hide = Vec::new();
    for (_, value) in reader.mapping(node, &["hide"])? {
        hide = reader.strings(&value)?;
    }
    Ok(hide)
}

/// The percent at `node`, from 0 to 100.
fn percent(reader: &Reader<'_>, node: &Node<'_>) -> Result<f64, String> {
    let value = match node.value {
        Value::Float(value) => Some(*value),
        Value::Int(value) => i32::try_from(*value).ok().map(f64::from),
        _ => None,
    };
    value
        .filter(|value| (0.0..=100.0).contains(value))
        .ok_or_else(|| {
            reader.error(
                &node.path,
                &format!(
                    "`{}` must be a percent from 0 to 100",
                    Reader::name(&node.path)
                ),
            )
        })
}
