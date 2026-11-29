//! The main text of a page, the comparison of the text of an old page with
//! its new page, and the check for mojibake (f0010).
//!
//! A migration can keep each URL and still lose content: a paragraph, the
//! rows of a table, or the special characters. A comparison of the full HTML
//! does not find this, because a redesign changes all the markup. So this
//! module compares the text that a reader sees:
//!
//! - [`Text::extract`] reads the main text of a page, one line for each
//!   block element. [`Selectors`] tell where the main text is, for each site.
//! - [`compare`] gives the similarity score of two texts and their diff.
//! - [`Text::mojibake`] finds broken special characters, for example `Ã¤` in
//!   place of `ä`.
//!
//! The module needs the Cargo feature `content`, which is on by default.
//!
//! # Example
//!
//! ```
//! use webdiff::content::{self, LineKind, Selectors, Text};
//!
//! let selectors = Selectors::default();
//! let old = Text::extract(
//!     b"<main><p>Call us from Monday to Friday.</p><p>We answer in a day.</p></main>",
//!     &selectors,
//! );
//! let new = Text::extract(
//!     b"<div><main><p>Call us from Monday to Saturday.</p></main></div>",
//!     &selectors,
//! );
//!
//! let comparison = content::compare(&old, &new);
//! assert!(comparison.score < 1.0);
//! let removed = comparison.diff.hunks[0]
//!     .lines
//!     .iter()
//!     .filter(|line| line.kind == LineKind::Removed)
//!     .count();
//! assert_eq!(removed, 2);
//! ```

mod compare;
mod extract;
mod mojibake;

use crate::Error;

pub use compare::{
    CONTEXT_LINES, Comparison, Diff, DiffLine, Hunk, LineKind, MAX_DIFF_LINES, Span, compare,
};
pub use mojibake::{MAX_FINDINGS, Mojibake, MojibakeKind};

/// The limit of the text of one page, in bytes. A page with more text keeps
/// its first lines up to the limit, and [`Text::truncated`] is true.
pub const MAX_TEXT_BYTES: usize = 512 * 1024;

/// The selector of the main text when a site gives none: the `main` element.
pub const DEFAULT_MAIN: &str = "main";

/// The selectors of the main text of the pages of one site. Each site of a
/// comparison has its own, because a redesign changes the markup.
///
/// The parser supports type, class, ID, and attribute selectors, the
/// combinators `E F` and `E > F`, `:not`, and `:nth-child`. It does not
/// support `+`, `~`, and `:has`. A selector can be a list, for example
/// `nav, .cookie-banner`.
///
/// # Example
///
/// ```
/// use webdiff::content::Selectors;
///
/// let selectors = Selectors::new(Some("#content"), &[".cookie-banner"])?;
/// assert_eq!(selectors.main(), "#content");
/// assert!(Selectors::new(Some("div["), &[] as &[&str]).is_err());
/// # Ok::<(), webdiff::Error>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selectors {
    main: String,
    exclude: Vec<String>,
}

impl Default for Selectors {
    /// The `main` element, and no excluded elements.
    fn default() -> Self {
        Self {
            main: DEFAULT_MAIN.to_owned(),
            exclude: Vec::new(),
        }
    }
}

impl Selectors {
    /// The selectors of a site: `main` selects the element of the main text,
    /// or [`DEFAULT_MAIN`] when it is `None`. `exclude` selects the elements
    /// to remove from the text, for example a cookie banner.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Selector`] for the first selector that is not valid,
    /// or that the parser does not support.
    pub fn new(main: Option<&str>, exclude: &[impl AsRef<str>]) -> Result<Self, Error> {
        let main = main.unwrap_or(DEFAULT_MAIN).trim().to_owned();
        let exclude: Vec<String> = exclude
            .iter()
            .map(|selector| selector.as_ref().trim().to_owned())
            .collect();
        for selector in std::iter::once(&main).chain(&exclude) {
            if let Err(error) = selector.parse::<lol_html::Selector>() {
                return Err(Error::Selector {
                    selector: selector.clone(),
                    reason: error.to_string(),
                });
            }
        }
        Ok(Self { main, exclude })
    }

    /// The selector of the element of the main text.
    pub fn main(&self) -> &str {
        &self.main
    }

    /// The selectors of the elements to remove from the text.
    pub fn exclude(&self) -> &[String] {
        &self.exclude
    }
}

/// Where the text of a page comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Source {
    /// An element matched the main selector of the site.
    Main,
    /// No element matched the main selector, so the text comes from the
    /// whole document, with no `header`, `nav`, `footer`, and `aside`.
    Body,
}

impl Source {
    /// The name of the source in a report: `main` or `body`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Body => "body",
        }
    }
}

/// The main text of one page: one line for each block element, with the
/// HTML entities decoded and each run of white space as one space.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    lines: Vec<String>,
    source: Source,
    truncated: bool,
}

impl Text {
    /// Reads the main text of the HTML `html`, with the `selectors` of its
    /// site. The HTML must be UTF-8: decode a page in an other charset
    /// first.
    ///
    /// The text has one line for each block element, for example `p`, `li`,
    /// `td`, and `h1`. It never has the text of `script`, `style`,
    /// `noscript`, `template`, and `title`, or of the excluded elements.
    /// When no element matches the main selector, the text comes from the
    /// whole document, and [`Text::source`] is [`Source::Body`].
    ///
    /// The extraction gives no error. A parse error stops it, and the text
    /// has the lines before the error.
    pub fn extract(html: &[u8], selectors: &Selectors) -> Self {
        extract::extract(html, selectors)
    }

    /// The text of `lines`, as from [`Source::Main`]. Each line is used as it
    /// is, so give lines with no line break. For a test, or for a text from
    /// an other source.
    pub fn from_lines<I, S>(lines: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            lines: lines.into_iter().map(Into::into).collect(),
            source: Source::Main,
            truncated: false,
        }
    }

    /// The lines of the text.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// True when the text has no line.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Where the text comes from: the main selector, or the whole document.
    pub fn source(&self) -> Source {
        self.source
    }

    /// True when the text of the page was longer than [`MAX_TEXT_BYTES`].
    /// Then the text has only the lines before the limit.
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// The mojibake of the text, at most [`MAX_FINDINGS`], in the order of
    /// the lines. See [`Mojibake`].
    pub fn mojibake(&self) -> Vec<Mojibake> {
        mojibake::find(&self.lines)
    }
}
