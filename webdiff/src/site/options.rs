//! The sites and the options of a comparison ([`Site`], [`Options`]).

use std::fmt;

use url::Url;

use super::FailClass;
use crate::crawl;
use crate::inventory::{MapRule, TrailingSlash};
use crate::utils::shown;

/// A site of a comparison: its start URL, and the options of its crawl. Each
/// site has its own options, for example the credentials of a staging site.
/// Its `Debug` form hides the password and the secrets of the options.
#[derive(Clone)]
pub struct Site {
    /// The start URL. A user name and a password in it go with each request
    /// of the crawl, as Basic Auth.
    pub start: Url,
    /// The options of the crawl.
    pub options: crawl::Options,
}

impl fmt::Debug for Site {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Site")
            .field("start", &shown(&self.start))
            .field("options", &self.options)
            .finish()
    }
}

impl Site {
    /// The site at `start`, with the default crawl options.
    pub fn new(start: Url) -> Self {
        Self {
            start,
            options: crawl::Options::default(),
        }
    }
}

/// The options of a comparison.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// The mapping rules of the old URLs to the new site, in order (see
    /// [`MapRule`]).
    pub rules: Vec<MapRule>,
    /// The rule for a trailing slash: by default, `/blog/` and `/blog` are
    /// the same page.
    pub trailing_slash: TrailingSlash,
    /// The result classes that make the comparison fail: a class with an
    /// entry is in [`Report::failing`](super::Report::failing). An empty list never fails.
    pub fail_on: Vec<FailClass>,
}
