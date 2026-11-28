//! Static files of a fixture site: path resolution, content types, and the
//! `{{origin}}` placeholder.

use std::path::{Path, PathBuf};

use percent_encoding::percent_decode_str;

/// The placeholder that the server replaces in text files and redirect
/// targets with its own origin, for example `http://127.0.0.1:53124`.
///
/// The port of a fixture server is random, so a fixture file cannot contain
/// an absolute URL of its own site. With the placeholder, `sitemap.xml`,
/// `robots.txt`, and canonical links can be absolute.
pub const ORIGIN_PLACEHOLDER: &str = "{{origin}}";

/// Maps a request path to a file in `site_dir`.
///
/// A path to a directory gives its `index.html`. The function refuses `.`
/// and `..` segments (path traversal), and segments that start with `_` or
/// `.`, so the route table and hidden files are never served.
pub(crate) fn resolve(site_dir: &Path, request_path: &str) -> Option<PathBuf> {
    let mut file = site_dir.to_path_buf();
    for segment in request_path.split('/').filter(|s| !s.is_empty()) {
        // A web server decodes the path, so `/de/%C3%BCber-uns/` is the
        // directory `de/über-uns`. The check comes after the decode, so
        // `%2F`, `%5C`, and `%2E%2E` cannot leave the site directory.
        let segment = percent_decode_str(segment).decode_utf8().ok()?;
        if segment.starts_with('.') || segment.starts_with('_') || segment.contains(['/', '\\']) {
            return None;
        }
        file.push(segment.as_ref());
    }
    if file.is_dir() {
        file.push("index.html");
    }
    file.is_file().then_some(file)
}

/// The `Content-Type` of a file, from its extension.
pub(crate) fn content_type(file: &Path) -> &'static str {
    match extension(file).as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("json") => "application/json",
        Some("xml") => "application/xml",
        Some("txt") => "text/plain; charset=utf-8",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

/// Whether the server replaces [`ORIGIN_PLACEHOLDER`] in this file.
pub(crate) fn has_placeholders(file: &Path) -> bool {
    matches!(
        extension(file).as_deref(),
        Some("html" | "htm" | "xml" | "txt")
    )
}

/// Replaces each [`ORIGIN_PLACEHOLDER`] in `bytes` with `origin`. Bytes that
/// are not UTF-8 stay as they are.
pub(crate) fn replace_origin(bytes: Vec<u8>, origin: &str) -> Vec<u8> {
    match String::from_utf8(bytes) {
        Ok(text) if text.contains(ORIGIN_PLACEHOLDER) => {
            text.replace(ORIGIN_PLACEHOLDER, origin).into_bytes()
        }
        Ok(text) => text.into_bytes(),
        Err(error) => error.into_bytes(),
    }
}

fn extension(file: &Path) -> Option<String> {
    file.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site_a() -> PathBuf {
        crate::default_sites_dir().join("site-a")
    }

    #[test]
    fn resolves_a_file_and_a_directory_index() {
        let dir = site_a();
        assert_eq!(resolve(&dir, "/about.html"), Some(dir.join("about.html")));
        assert_eq!(resolve(&dir, "/"), Some(dir.join("index.html")));
        assert_eq!(
            resolve(&dir, "/de/produkte/"),
            Some(dir.join("de/produkte/index.html"))
        );
        assert_eq!(
            resolve(&dir, "/de/produkte"),
            Some(dir.join("de/produkte/index.html"))
        );
    }

    #[test]
    fn refuses_traversal_hidden_and_internal_paths() {
        let dir = crate::default_sites_dir().join("site-b");
        assert_eq!(resolve(&dir, "/../site-a/about.html"), None);
        // Encoded forms of the same paths, after the decode.
        assert_eq!(resolve(&dir, "/%2E%2E/site-a/about.html"), None);
        assert_eq!(resolve(&dir, "/x%2F..%2F..%2Fsite-a/about.html"), None);
        assert_eq!(resolve(&dir, "/x%5C..%5Csite-a/about.html"), None);
        assert_eq!(resolve(&dir, "/%5Froutes.toml"), None);
        assert_eq!(resolve(&dir, "/./about.html"), None);
        assert_eq!(resolve(&dir, "/_routes.toml"), None);
        assert_eq!(resolve(&dir, "/.hidden"), None);
        assert_eq!(resolve(&dir, "/does-not-exist.html"), None);
    }

    #[test]
    fn decodes_an_encoded_path() {
        let dir = site_a();
        assert_eq!(resolve(&dir, "/%61bout.html"), Some(dir.join("about.html")));
    }

    #[test]
    fn maps_extensions_to_content_types() {
        assert_eq!(
            content_type(Path::new("a/index.HTML")),
            "text/html; charset=utf-8"
        );
        assert_eq!(content_type(Path::new("sitemap.xml")), "application/xml");
        assert_eq!(
            content_type(Path::new("robots.txt")),
            "text/plain; charset=utf-8"
        );
        assert_eq!(content_type(Path::new("logo.png")), "image/png");
        assert_eq!(
            content_type(Path::new("archive.tar")),
            "application/octet-stream"
        );
        assert_eq!(
            content_type(Path::new("no-extension")),
            "application/octet-stream"
        );
    }

    #[test]
    fn replaces_the_origin_in_text_files_only() {
        assert!(has_placeholders(Path::new("sitemap.xml")));
        assert!(has_placeholders(Path::new("page.html")));
        assert!(!has_placeholders(Path::new("logo.png")));

        let out = replace_origin(
            b"<loc>{{origin}}/a.html</loc><loc>{{origin}}/</loc>".to_vec(),
            "http://127.0.0.1:9000",
        );
        assert_eq!(
            out,
            b"<loc>http://127.0.0.1:9000/a.html</loc><loc>http://127.0.0.1:9000/</loc>"
        );
        let binary = vec![0xff, 0xfe, b'{'];
        assert_eq!(replace_origin(binary.clone(), "http://x"), binary);
    }
}
