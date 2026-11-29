//! The comparison of the metadata of an old page with its new page.

use url::Url;

use super::Metadata;
use crate::inventory::Normalizer;

/// A field of [`Metadata`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    /// The `<title>`.
    Title,
    /// The meta description.
    Description,
    /// The meta robots value.
    Robots,
    /// The canonical link.
    Canonical,
    /// The `hreflang` links.
    Hreflang,
    /// The first `<h1>`.
    H1,
    /// `og:title`.
    OgTitle,
    /// `og:description`.
    OgDescription,
    /// `og:image`.
    OgImage,
    /// The `@type` values of the JSON-LD blocks.
    JsonLd,
}

impl Field {
    /// Each field, in the order of the report.
    pub const ALL: [Field; 10] = [
        Field::Title,
        Field::Description,
        Field::Robots,
        Field::Canonical,
        Field::Hreflang,
        Field::H1,
        Field::OgTitle,
        Field::OgDescription,
        Field::OgImage,
        Field::JsonLd,
    ];

    /// The name of the field in the report.
    pub fn name(self) -> &'static str {
        match self {
            Field::Title => "title",
            Field::Description => "description",
            Field::Robots => "robots",
            Field::Canonical => "canonical",
            Field::Hreflang => "hreflang",
            Field::H1 => "h1",
            Field::OgTitle => "og_title",
            Field::OgDescription => "og_description",
            Field::OgImage => "og_image",
            Field::JsonLd => "json_ld",
        }
    }
}

/// How a field of the new page differs from the field of the old page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Both pages have the field, with different values.
    Changed,
    /// The old page has the field, and the new page does not.
    MissingOnNew,
    /// The new page has the field, and the old page does not.
    NewOnNew,
}

impl Change {
    /// The name of the change in the report.
    pub fn name(self) -> &'static str {
        match self {
            Change::Changed => "changed",
            Change::MissingOnNew => "missing_on_new",
            Change::NewOnNew => "new_on_new",
        }
    }
}

/// One difference of a page pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    /// The field.
    pub field: Field,
    /// How the field differs.
    pub change: Change,
    /// The value of the old page, in its text form.
    pub old: Option<String>,
    /// The value of the new page, in its text form.
    pub new: Option<String>,
}

/// The differences of the fields of `old`, an old page, and `new`, its new
/// page, in the order of [`Field::ALL`].
///
/// A text field differs when its text differs. A URL field of the old page
/// (the canonical link, the `hreflang` links, and `og:image`) goes through
/// `expected` first: the URL of the new site that the old URL maps to, for
/// example with the mapping rules of the inventory comparison. `normalizer`
/// decides which URLs are the same. So a canonical link of each page to
/// itself is no difference.
pub fn compare(
    old: &Metadata,
    new: &Metadata,
    expected: impl Fn(&Url) -> Url,
    normalizer: &Normalizer,
) -> Vec<Difference> {
    let key = |url: &Url| normalizer.key(url);
    let old_url = |url: &Option<Url>| url.as_ref().map(|url| key(&expected(url)));
    let new_url = |url: &Option<Url>| url.as_ref().map(key);
    let text = |url: &Option<Url>| url.as_ref().map(ToString::to_string);
    let hreflang = |links: &[(String, Url)]| -> Option<String> {
        (!links.is_empty()).then(|| {
            links
                .iter()
                .map(|(language, url)| format!("{language}={url}"))
                .collect::<Vec<_>>()
                .join(" ")
        })
    };
    let hreflang_keys = |links: &[(String, Url)], map: bool| -> Vec<(String, String)> {
        let mut keys: Vec<(String, String)> = links
            .iter()
            .map(|(language, url)| {
                let url = if map { expected(url) } else { url.clone() };
                (language.clone(), key(&url))
            })
            .collect();
        keys.sort();
        keys
    };
    let types = |types: &[String]| (!types.is_empty()).then(|| types.join(" "));

    let mut differences = Vec::new();
    for field in Field::ALL {
        // The values to compare, and the values for the report.
        let (same, old_value, new_value) = match field {
            Field::Title => (old.title == new.title, old.title.clone(), new.title.clone()),
            Field::Description => (
                old.description == new.description,
                old.description.clone(),
                new.description.clone(),
            ),
            Field::Robots => (
                old.robots == new.robots,
                old.robots.clone(),
                new.robots.clone(),
            ),
            Field::Canonical => (
                old_url(&old.canonical) == new_url(&new.canonical),
                text(&old.canonical),
                text(&new.canonical),
            ),
            Field::Hreflang => (
                hreflang_keys(&old.hreflang, true) == hreflang_keys(&new.hreflang, false),
                hreflang(&old.hreflang),
                hreflang(&new.hreflang),
            ),
            Field::H1 => (old.h1 == new.h1, old.h1.clone(), new.h1.clone()),
            Field::OgTitle => (
                old.og_title == new.og_title,
                old.og_title.clone(),
                new.og_title.clone(),
            ),
            Field::OgDescription => (
                old.og_description == new.og_description,
                old.og_description.clone(),
                new.og_description.clone(),
            ),
            Field::OgImage => (
                old_url(&old.og_image) == new_url(&new.og_image),
                text(&old.og_image),
                text(&new.og_image),
            ),
            Field::JsonLd => (
                old.json_ld_types == new.json_ld_types,
                types(&old.json_ld_types),
                types(&new.json_ld_types),
            ),
        };
        if same {
            continue;
        }
        let change = match (&old_value, &new_value) {
            (Some(_), None) => Change::MissingOnNew,
            (None, Some(_)) => Change::NewOnNew,
            _ => Change::Changed,
        };
        differences.push(Difference {
            field,
            change,
            old: old_value,
            new: new_value,
        });
    }
    differences
}
