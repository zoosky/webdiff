//! The result classes that make a comparison fail ([`FailClass`]).

/// A result class that makes a comparison fail (see [`Options::fail_on`](super::Options::fail_on)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FailClass {
    /// A page of the old site that does not exist on the new site.
    Missing,
    /// A page of the new site that no page of the old site maps to.
    New,
    /// An SEO result: a difference of a page pair, or a problem of the new
    /// site.
    Seo,
    /// A result of the link check of the new site, except `redirected`
    /// (f0011).
    Links,
    /// A content result: a page pair whose text changed below the threshold,
    /// or a page of the new site with mojibake that its old page does not
    /// have (f0010).
    #[cfg(feature = "content")]
    Content,
    /// A visual result: a page pair whose screenshot differs from the
    /// snapshot above the threshold (f0012).
    #[cfg(feature = "visual")]
    Visual,
}

impl FailClass {
    /// The name of the class in the report: `missing`, `new`, `seo`,
    /// `links`, `content`, or `visual`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::New => "new",
            Self::Seo => "seo",
            Self::Links => "links",
            #[cfg(feature = "content")]
            Self::Content => "content",
            #[cfg(feature = "visual")]
            Self::Visual => "visual",
        }
    }
}
