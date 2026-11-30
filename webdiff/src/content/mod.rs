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

/// The crawl reads the text and the metadata of a page in one parse (f0024).
#[cfg(feature = "crawl")]
pub(crate) use extract::TextParser;
mod mojibake;

use crate::Error;

pub use compare::{
    CONTEXT_LINES, Comparison, Diff, DiffLine, Hunk, LineKind, MAX_DIFF_LINES, MAX_EXACT_WORDS,
    Span, compare,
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
/// let selectors = Selectors::new("#content")?.with_exclude([".cookie-banner", "aside"])?;
/// assert_eq!(selectors.main(), "#content");
/// assert_eq!(selectors.exclude(), [".cookie-banner", "aside"]);
/// assert!(Selectors::new("div[").is_err());
/// # Ok::<(), webdiff::Error>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selectors {
    main: String,
    exclude: Vec<String>,
}

impl Default for Selectors {
    /// The `main` element ([`DEFAULT_MAIN`]), and no excluded elements.
    fn default() -> Self {
        Self {
            main: DEFAULT_MAIN.to_owned(),
            exclude: Vec::new(),
        }
    }
}

impl Selectors {
    /// The selectors of a site whose main text is in the element of the
    /// selector `main`, with no excluded elements.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Selector`] when `main` is not valid, or when the
    /// parser does not support it.
    pub fn new(main: &str) -> Result<Self, Error> {
        let main = checked(main)?;
        Ok(Self {
            main,
            exclude: Vec::new(),
        })
    }

    /// These selectors, with the selectors `exclude` of the elements to
    /// remove from the text, for example a cookie banner. They replace the
    /// excluded elements of `self`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Selector`] for the first selector that is not valid,
    /// or that the parser does not support.
    pub fn with_exclude<I, S>(mut self, exclude: I) -> Result<Self, Error>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.exclude = exclude
            .into_iter()
            .map(|selector| checked(selector.as_ref()))
            .collect::<Result<_, _>>()?;
        Ok(self)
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

/// `selector` with no white space at the start and the end, when the parser
/// accepts it.
fn checked(selector: &str) -> Result<String, Error> {
    let selector = selector.trim();
    match selector.parse::<lol_html::Selector>() {
        Ok(_) => Ok(selector.to_owned()),
        Err(error) => Err(Error::Selector {
            selector: selector.to_owned(),
            reason: error.to_string(),
        }),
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

    /// The text of a snapshot (f0013): its lines, its source, and true when
    /// the read stopped at the size limit.
    #[cfg(all(feature = "crawl", feature = "seo"))]
    pub(crate) fn from_parts(lines: Vec<String>, source: Source, truncated: bool) -> Self {
        Self {
            lines,
            source,
            truncated,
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
