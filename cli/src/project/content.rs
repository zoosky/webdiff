//! The readers of the `content` keys of the project file (f0010): the
//! `content` section of each site, and the `content` section of the file.

use webdiff::content::Selectors;

use super::ContentSection;
use super::reader::{Node, Reader};

/// The `content` section of a site: the selectors of its main text,
/// `main_selector` and `exclude`. A selector that is not valid is an error at
/// its position in the file, also an item of `exclude`.
pub(super) fn read_selectors(reader: &Reader<'_>, node: &Node<'_>) -> Result<Selectors, String> {
    let mut selectors = Selectors::default();
    let mut exclude = Vec::new();
    for (key, value) in reader.mapping(node, &["main_selector", "exclude"])? {
        if key == "main_selector" {
            selectors = Selectors::new(reader.string(&value)?)
                .map_err(|error| reader.error(&value.path, &error.to_string()))?;
        } else {
            for item in reader.sequence(&value)? {
                let selector = reader.string(&item)?;
                // A check of each selector alone, for the position of the
                // item that is not valid.
                Selectors::default()
                    .with_exclude([selector])
                    .map_err(|error| reader.error(&item.path, &error.to_string()))?;
                exclude.push(selector.to_owned());
            }
        }
    }
    selectors
        .with_exclude(&exclude)
        .map_err(|error| reader.error(&node.path, &error.to_string()))
}

/// The `content` section of the file: the threshold of a `changed` page
/// pair.
pub(super) fn read_content(reader: &Reader<'_>, node: &Node<'_>) -> Result<ContentSection, String> {
    let mut section = ContentSection::default();
    for (_, value) in reader.mapping(node, &["threshold"])? {
        section.threshold = Some(reader.fraction(&value)?);
    }
    Ok(section)
}
