//! The names of the page files of a snapshot, and the time of a snapshot
//! (f0013).

use std::time::{SystemTime, UNIX_EPOCH};

use url::Url;

/// The largest number of characters of the slug of a file name.
const SLUG_LIMIT: usize = 60;

/// The name of the file of the page at `url`: a slug of its path, and a hash
/// of the whole URL, for example `de-produkte_9e2b5f4a3c1d7e60.json`.
///
/// - The slug makes a diff readable. Each character that is not an ASCII
///   letter or digit becomes `-`, and the slug keeps at most 60 characters.
///   The root path gives `index`. A page on an other origin than `origin`
///   has its host in front.
/// - The hash keeps two URLs apart that give the same slug: `/About.html`
///   and `/about.html` on a file system that ignores case, a query, or a
///   long path. It has 64 bits, so many query forms of one path stay apart.
///   It is the same in each version of webdiff.
pub(super) fn page_file(url: &Url, origin: &Url) -> String {
    let mut text = String::new();
    if url.origin() != origin.origin() {
        text.push_str(url.host_str().unwrap_or_default());
        text.push('-');
    }
    text.push_str(url.path());
    format!(
        "{}_{:016x}.json",
        slug(&text),
        fnv1a(url.as_str().as_bytes())
    )
}

/// The name of the images of a comparison of the pages `old` and `new`
/// (f0020): a slug of the path of `old`, and a hash of both URLs, for
/// example `about-html_9e2b5f4a3c1d7e60`. Two comparisons that share a
/// directory of images then keep their images apart.
#[cfg(feature = "visual")]
pub(crate) fn pair_name(old: &Url, new: &Url) -> String {
    let both = format!("{}\n{}", old.as_str(), new.as_str());
    format!("{}_{:016x}", slug(old.path()), fnv1a(both.as_bytes()))
}

/// The slug of `text` for a file name: each character that is not an ASCII
/// letter or digit becomes `-`, with no `-` two times in a row, and at most
/// [`SLUG_LIMIT`] characters. An empty slug gives `index`.
fn slug(text: &str) -> String {
    let mut slug = String::new();
    for c in text.chars() {
        let c = if c.is_ascii_alphanumeric() { c } else { '-' };
        if !(c == '-' && (slug.is_empty() || slug.ends_with('-'))) {
            slug.push(c);
        }
    }
    let slug: String = slug
        .trim_end_matches('-')
        .chars()
        .take(SLUG_LIMIT)
        .collect();
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "index".to_owned()
    } else {
        slug.to_owned()
    }
}

/// The 64-bit FNV-1a hash of `bytes`. The hasher of the standard library can
/// change between versions of Rust, so a file name cannot use it.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// The time now, in UTC, as RFC 3339 with seconds, for example
/// `2026-11-30T14:05:09Z`.
pub(super) fn now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    rfc3339(seconds)
}

/// `seconds` after 1970-01-01 in UTC, as RFC 3339.
fn rfc3339(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let rest = seconds % 86_400;
    // The civil date of a day count (Howard Hinnant, "chrono-Compatible
    // Low-Level Date Algorithms").
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest % 3_600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn a_file_name_has_a_slug_and_a_hash_of_the_url() {
        let origin = url("https://www.example.com/");
        let name = |text: &str| page_file(&url(text), &origin);

        assert!(name("https://www.example.com/").starts_with("index_"));
        assert!(name("https://www.example.com/de/produkte/").starts_with("de-produkte_"));
        assert!(name("https://cdn.example/a.png").starts_with("cdn-example-a-png_"));
        // Two URLs with one slug get two names.
        assert_ne!(
            name("https://www.example.com/About.html"),
            name("https://www.example.com/about.html")
        );
        assert_ne!(
            name("https://www.example.com/s?q=1"),
            name("https://www.example.com/s?q=2")
        );
        // The name stays the same: no random seed, and no change between
        // versions of Rust.
        assert_eq!(
            name("https://www.example.com/a.html"),
            "a-html_d881a813677fb705.json"
        );
        let long = name(&format!("https://www.example.com/{}", "x".repeat(200)));
        assert_eq!(long.len(), 60 + "_0000000000000000.json".len());
    }

    #[test]
    fn the_time_is_rfc_3339_in_utc() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(1_796_652_309), "2026-12-07T14:05:09Z");
        assert!(now().ends_with('Z'));
    }
}
