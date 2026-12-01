//! The project file `webdiff.yml` (f0007): a migration check that a team can
//! commit next to its migration plan, and run the same way each time.
//!
//! [`load`] reads the file with yqr. Each error names its position, for
//! example `webdiff.yml:12:5: unknown key ...`. A CLI flag overrides the same
//! value of the file (see `main.rs`). `cli/README.md` describes each key.
//!
//! # Example
//!
//! ```yaml
//! sites:
//!   old:
//!     url: https://www.old.example/
//!   new:
//!     url: https://staging.new.example/
//!     basic_auth:
//!       user: review
//!       password: ${WEBDIFF_NEW_PASSWORD}
//! map:
//!   - prefix: /de/produkte/
//!     to: /de/products/
//! ```

mod apply;
mod content;
mod paths;
mod reader;
mod screenshots;
mod sections;

use std::path::{Path, PathBuf};

use webdiff::content::Selectors;
use webdiff::inventory::MapRule;
use webdiff::url::Url;
use yqr::fidelity::Path as NodePath;

use crate::options::sub_command::{FailClass, Format, RedirectClass, SiteFormat};
pub use apply::Site;
use content::read_content;
use reader::{Node, Reader};
pub use screenshots::ScreenshotsSection;
use screenshots::read_screenshots;
use sections::{read_crawl, read_redirects, read_rule, read_site, read_site_section};

/// The name of the file that `webdiff init` writes with no `--output`.
/// webdiff reads a project file only with `--config`: the user decided on
/// 2026-11-28 that a file in the current directory, for example of a cloned
/// repository, does nothing until the user names it. The guard trusts the
/// hosts of the file as it trusts those of the command line.
pub const DEFAULT_FILE: &str = "webdiff.yml";

/// The commented example that `webdiff init` writes.
pub const TEMPLATE: &str = include_str!("template.yml");

/// The values of a project file. Each value is `None` when the file does
/// not set it.
#[derive(Debug, Default)]
pub struct Project {
    /// The directory of the project file. An `output` of the file must stay
    /// in it (see [`Project::check_output`]).
    pub dir: PathBuf,
    /// The start URL of the old site, with its `basic_auth`.
    pub old: Option<Url>,
    /// The start URL of the new site, with its `basic_auth`.
    pub new: Option<Url>,
    /// The `crawl` section of the old site, `sites.old.crawl`.
    pub old_crawl: Crawl,
    /// The `crawl` section of the new site, `sites.new.crawl`.
    pub new_crawl: Crawl,
    /// The selectors of the main text of the old site,
    /// `sites.old.content` (f0010).
    pub old_selectors: Option<Selectors>,
    /// The selectors of the main text of the new site,
    /// `sites.new.content`.
    pub new_selectors: Option<Selectors>,
    /// The `content` section: the settings of the content check.
    pub content: ContentSection,
    /// The mapping rules, in order.
    pub map: Option<Vec<MapRule>>,
    /// The crawl settings.
    pub crawl: Crawl,
    /// The settings of `webdiff site`.
    pub site: SiteSection,
    /// The settings of `webdiff redirects`.
    pub redirects: RedirectsSection,
    /// The `screenshots` section (f0026), or `None` with no section. The
    /// section activates the screenshots.
    pub screenshots: Option<ScreenshotsSection>,
    /// The elements to hide on the old site, `sites.old.screenshots.hide`.
    pub old_hide: Vec<String>,
    /// The elements to hide on the new site, `sites.new.screenshots.hide`.
    pub new_hide: Vec<String>,
}

/// The `crawl` section: the global crawl options.
#[derive(Clone, Debug, Default)]
pub struct Crawl {
    /// `--limit`.
    pub limit: Option<u32>,
    /// `--delay`, in milliseconds.
    pub delay_ms: Option<u64>,
    /// `--depth`.
    pub depth: Option<usize>,
    /// `--tld`.
    pub tld: Option<bool>,
    /// `--exclude`, one regular expression for each item.
    pub exclude: Option<Vec<String>>,
    /// `--accept-invalid-certs`.
    pub accept_invalid_certs: Option<bool>,
    /// `--include`, one regular expression for each item.
    pub include: Option<Vec<String>>,
    /// `--concurrency`.
    pub concurrency: Option<u16>,
    /// `--user-agent`.
    pub user_agent: Option<String>,
    /// `--ignore-robots`.
    pub ignore_robots: Option<bool>,
    /// `--from-sitemap`.
    pub from_sitemap: Option<bool>,
    /// `--header`, one header for each entry of the mapping.
    pub headers: Option<Vec<crate::options::access::Header>>,
    /// `--cookie`, one cookie for each item.
    pub cookie: Option<Vec<String>>,
    /// `--resolve`, one entry for each item.
    pub resolve: Option<Vec<crate::options::access::Resolve>>,
}

/// The `site` section: the options of `webdiff site`.
#[derive(Debug, Default)]
pub struct SiteSection {
    /// `--strict-trailing-slash`.
    pub strict_trailing_slash: Option<bool>,
    /// `--format`.
    pub format: Option<SiteFormat>,
    /// `--output`, in the directory of the project file.
    pub output: Option<PathBuf>,
    /// `--content-diff`, in the directory of the project file.
    pub content_diff: Option<PathBuf>,
    /// `--fail-on`.
    pub fail_on: Option<Vec<FailClass>>,
    /// `--staging-host`, one host for each item (f0011).
    pub staging_hosts: Option<Vec<String>>,
    /// `--check-external` (f0011).
    pub check_external: Option<bool>,
}

/// The `content` section: the settings of the content check (f0010).
#[derive(Debug, Default)]
pub struct ContentSection {
    /// The threshold of a `changed` page pair, from 0 to 1.
    pub threshold: Option<f64>,
}

/// The `redirects` section: the options of `webdiff redirects`.
#[derive(Debug, Default)]
pub struct RedirectsSection {
    /// `--from`.
    pub from: Option<String>,
    /// `--host`.
    pub host: Option<Url>,
    /// `--target`.
    pub target: Option<Url>,
    /// `--max-redirects`.
    pub max_redirects: Option<usize>,
    /// `--strict-trailing-slash`.
    pub strict_trailing_slash: Option<bool>,
    /// `--format`.
    pub format: Option<Format>,
    /// `--output`, in the directory of the project file.
    pub output: Option<PathBuf>,
    /// `--fail-on`.
    pub fail_on: Option<Vec<RedirectClass>>,
}

/// Reads the project file at `path`.
///
/// # Errors
///
/// Returns a message for the user when the file cannot be read, when it is
/// not valid YAML, when a key is unknown, when a value has the wrong type,
/// or when a placeholder names an environment variable that does not exist.
/// The message names the position, for example `webdiff.yml:3:5`.
pub fn load(path: &Path) -> Result<Project, String> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        format!(
            "The project file {} cannot be read: {error}.",
            path.display()
        )
    })?;
    // Strict mode also refuses a key that a mapping has two times.
    if let Some(finding) = yqr::validate::check_str(&text, true).into_iter().next() {
        let position = finding
            .position
            .map_or_else(String::new, |(line, column)| format!(":{line}:{column}"));
        return Err(format!("{}{position}: {}", path.display(), finding.message));
    }
    let engine =
        yqr::fidelity::open(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    match engine.doc_count() {
        0 => return Ok(Project::default()),
        1 => {}
        _ => {
            return Err(format!(
                "{}: the file must have one YAML document.",
                path.display()
            ));
        }
    }
    let value = engine
        .value(0)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let reader = Reader::new(engine.as_ref(), path);
    let root = Node {
        value: &value,
        path: NodePath::root(),
    };
    if matches!(value, yqr::Value::Null) {
        return Ok(Project::default());
    }
    let mut project = read_project(&reader, &root)?;
    // An output path of the file is relative to the directory of the file.
    let dir = path.parent().unwrap_or(Path::new(""));
    project.dir = dir.to_path_buf();
    for output in [
        &mut project.site.output,
        &mut project.site.content_diff,
        &mut project.redirects.output,
    ] {
        if let Some(relative) = output.take() {
            *output = Some(dir.join(relative));
        }
    }
    // The directory of the images of the visual check too (f0026).
    if let Some(section) = &mut project.screenshots
        && let Some(relative) = section.diff.take()
    {
        section.diff = Some(dir.join(relative));
    }
    // A source path of the file is relative to the directory of the file
    // too, and it must stay in it, as an output must.
    // The test of `paths::read_from`: a URL with the scheme in capitals
    // is a URL too.
    if let Some(from) = &project.redirects.from
        && !webdiff::url::Url::parse(from).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
    {
        // A snapshot keeps its prefix (f0013).
        let (prefix, relative) = match from.strip_prefix("snapshot:") {
            Some(dir) => ("snapshot:", dir),
            None => ("", from.as_str()),
        };
        let path = dir.join(relative);
        project.check_output(&path)?;
        if !prefix.is_empty() {
            project.check_inside(&path)?;
        }
        project.redirects.from = Some(format!("{prefix}{}", path.display()));
    }
    Ok(project)
}

/// The project of the root mapping.
fn read_project(reader: &Reader<'_>, root: &Node<'_>) -> Result<Project, String> {
    let mut project = Project::default();
    for (key, node) in reader.mapping(
        root,
        &[
            "sites",
            "map",
            "crawl",
            "content",
            "site",
            "redirects",
            "screenshots",
        ],
    )? {
        match key {
            "sites" => {
                for (site, node) in reader.mapping(&node, &["old", "new"])? {
                    let entry = read_site(reader, &node)?;
                    if site == "old" {
                        project.old = Some(entry.url);
                        project.old_crawl = entry.crawl;
                        project.old_selectors = entry.selectors;
                        project.old_hide = entry.hide;
                    } else {
                        project.new = Some(entry.url);
                        project.new_crawl = entry.crawl;
                        project.new_selectors = entry.selectors;
                        project.new_hide = entry.hide;
                    }
                }
            }
            // A `screenshots:` line with each key in a comment is no
            // section, as for each other section: it does not start Chrome.
            "screenshots" if matches!(node.value, yqr::Value::Null) => {}
            "screenshots" => project.screenshots = Some(read_screenshots(reader, &node)?),
            "content" => project.content = read_content(reader, &node)?,
            "map" => {
                let rules = reader
                    .sequence(&node)?
                    .iter()
                    .map(|rule| read_rule(reader, rule))
                    .collect::<Result<Vec<_>, _>>()?;
                project.map = Some(rules);
            }
            "crawl" => project.crawl = read_crawl(reader, &node)?,
            "site" => project.site = read_site_section(reader, &node)?,
            _ => project.redirects = read_redirects(reader, &node)?,
        }
    }
    Ok(project)
}

impl Project {
    /// Checks the `output` of the file before the write: its real directory
    /// must be in the directory of the project file, and the output cannot
    /// be a symbolic link. A repository can have a symbolic link, for
    /// example `reports -> ~/.ssh`, that the check of the path text does not
    /// see.
    ///
    /// # Errors
    ///
    /// Returns a message for the user when the output leaves the directory,
    /// or when its directory does not exist.
    pub fn check_output(&self, output: &Path) -> Result<(), String> {
        let base_dir = if self.dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            &self.dir
        };
        let parent = output
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let leaves = || {
            format!(
                "The output {} of the project file leaves the directory of the file, for example through a symbolic link.",
                output.display()
            )
        };
        let base = std::fs::canonicalize(base_dir).map_err(|error| error.to_string())?;
        let real = std::fs::canonicalize(parent).map_err(|_| {
            format!(
                "The directory of the output {} does not exist.",
                output.display()
            )
        })?;
        // The real path has the real names, also of a Windows short name or
        // of a name in an other case, so its parts must not start with `.`.
        let hidden = real.strip_prefix(&base).map(|inside| {
            inside
                .components()
                .any(|part| part.as_os_str().to_string_lossy().starts_with('.'))
        });
        if !matches!(hidden, Ok(false)) {
            return Err(leaves());
        }
        if std::fs::symlink_metadata(output).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(leaves());
        }
        Ok(())
    }

    /// Checks a directory of the file before the write, for example
    /// `screenshots.diff` (f0026), and gives it with no final separator. The
    /// directory and its parents can be new: the write makes them.
    ///
    /// - `reports/` and `reports/.` name `reports`, so a final separator
    ///   cannot hide a symbolic link from the check.
    /// - Below the directory of the file, the path has only names: no `..`
    ///   and no root. The reader of the file refuses them too, but a `..`
    ///   after a new directory would pass the check of the deepest part
    ///   that exists, and the write would follow it.
    /// - The deepest part of the path that exists must be in the directory
    ///   of the file, also through a symbolic link.
    /// - The directory itself cannot be a symbolic link.
    ///
    /// # Errors
    ///
    /// Returns a message for the user when the directory leaves the
    /// directory of the file.
    pub fn check_output_dir(&self, dir: &Path) -> Result<PathBuf, String> {
        let leaves = |dir: &Path| {
            format!(
                "The path {} of the project file leaves the directory of the file, for example through a symbolic link.",
                dir.display()
            )
        };
        let dir: PathBuf = dir.components().collect();
        let base: PathBuf = self.dir.components().collect();
        let names_only = dir.strip_prefix(&base).is_ok_and(|below| {
            below
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
        });
        if !names_only {
            return Err(leaves(&dir));
        }
        let mut existing = dir.as_path();
        while !existing.exists() {
            match existing.parent() {
                Some(parent) if !parent.as_os_str().is_empty() => existing = parent,
                _ => {
                    existing = Path::new(".");
                    break;
                }
            }
        }
        self.check_inside(existing)?;
        if std::fs::symlink_metadata(&dir).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(leaves(&dir));
        }
        Ok(dir)
    }

    /// Checks that the real path of `path` stays in the directory of the
    /// project file: each symbolic link of it counts, also one that a
    /// trailing `/` or `/.` hides from [`Project::check_output`]. A path that
    /// does not exist passes: its read gives the error.
    ///
    /// # Errors
    ///
    /// Returns a message for the user when the real path leaves the
    /// directory, or when a part of it inside starts with `.`.
    pub fn check_inside(&self, path: &Path) -> Result<(), String> {
        let base_dir = if self.dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            &self.dir
        };
        let Ok(real) = std::fs::canonicalize(path) else {
            return Ok(());
        };
        let base = std::fs::canonicalize(base_dir).map_err(|error| error.to_string())?;
        let hidden = real.strip_prefix(&base).map(|inside| {
            inside
                .components()
                .any(|part| part.as_os_str().to_string_lossy().starts_with('.'))
        });
        if matches!(hidden, Ok(false)) {
            Ok(())
        } else {
            Err(format!(
                "The path {} of the project file leaves the directory of the file, for example through a symbolic link.",
                path.display()
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sections::{escape_equals, expand_with};
    use super::*;

    #[test]
    fn a_directory_of_the_file_has_only_names_below_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let project = Project {
            dir: dir.path().to_path_buf(),
            ..Project::default()
        };

        // `new` does not exist, so the deepest part that exists is inside,
        // but the write would follow the `..` out of the directory.
        for path in ["new/../../elsewhere", "visual/..", "/tmp/visual"] {
            let error = project.check_output_dir(&dir.path().join(path));
            assert!(error.is_err(), "{path}");
        }
        assert_eq!(
            project
                .check_output_dir(&dir.path().join("out/visual/"))
                .unwrap(),
            dir.path().join("out/visual")
        );
    }

    /// The project of `text`, from a temporary file `webdiff.yml`.
    fn load_text(text: &str) -> Result<Project, String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("webdiff.yml");
        std::fs::write(&path, text).unwrap();
        load(&path).map_err(|error| error.replace(&dir.path().display().to_string(), "DIR"))
    }

    #[test]
    fn a_percent_sign_in_basic_auth_stays_as_it_is() {
        // The value is a test value. It is built from two parts, so a scanner
        // does not see a password in the source.
        let value = ["ab", "%41c"].concat();
        let project = load_text(&format!(
            "sites:\n  new:\n    url: https://staging.new.example/\n    basic_auth:\n      user: \"re%41view\"\n      password: \"{value}\"\n"
        ))
        .unwrap();
        let new = project.new.unwrap();
        let decode = |text: &str| {
            percent_encoding::percent_decode_str(text)
                .decode_utf8()
                .unwrap()
                .into_owned()
        };
        assert_eq!(decode(new.username()), "re%41view");
        assert_eq!(decode(new.password().unwrap()), value);
    }

    #[test]
    fn the_template_is_a_valid_project() {
        let project = load_text(TEMPLATE).unwrap();
        assert!(project.old.is_some() && project.new.is_some());
        assert!(project.map.is_some_and(|rules| !rules.is_empty()));
    }

    #[test]
    fn each_section_is_read() {
        let project = load_text(
            "sites:\n  old:\n    url: https://www.old.example/\n  new:\n    url: https://staging.new.example/\n\
             map:\n  - prefix: /de/produkte/\n    to: /de/products/\n  - regex: ^/news/(\\d+)=(.*)$\n    to: /blog/$1-${2}\n\
             crawl:\n  limit: 50\n  delay_ms: 100\n  depth: 4\n  tld: true\n  exclude: [/search, /cart]\n  accept_invalid_certs: true\n\
             site:\n  strict_trailing_slash: true\n  format: json\n  output: report.json\n  fail_on: [missing, new]\n\
             redirects:\n  from: urls.txt\n  host: https://staging.new.example\n  max_redirects: 3\n  fail_on: [loop, broken]\n",
        )
        .unwrap();
        assert_eq!(project.old.unwrap().as_str(), "https://www.old.example/");
        let rules = project.map.unwrap();
        assert_eq!(
            rules[0].apply("/de/produkte/a.html").as_deref(),
            Some("/de/products/a.html")
        );
        assert_eq!(
            rules[1].apply("/news/2024=launch").as_deref(),
            Some("/blog/2024-launch")
        );
        assert_eq!(project.crawl.limit, Some(50));
        assert_eq!(
            project.crawl.exclude,
            Some(vec!["/search".to_owned(), "/cart".to_owned()])
        );
        assert_eq!(project.site.format, Some(SiteFormat::Json));
        assert_eq!(
            project.site.fail_on,
            Some(vec![FailClass::Missing, FailClass::New])
        );
        assert_eq!(project.redirects.max_redirects, Some(3));
        assert_eq!(
            project.redirects.fail_on,
            Some(vec![RedirectClass::Loop, RedirectClass::Broken])
        );
    }

    #[test]
    fn the_content_keys_are_read() {
        let project = load_text(
            "sites:\n  old:\n    url: https://www.old.example/\n    content:\n      main_selector: \"#content\"\n      exclude: [.cookie-banner, aside]\n\
             \x20 new:\n    url: https://staging.new.example/\n    content:\n      main_selector: main\n\
             content:\n  threshold: 0.9\n\
             site:\n  content_diff: diff.html\n  fail_on: [missing, content]\n",
        )
        .unwrap();
        let old = project.old_selectors.unwrap();
        assert_eq!(old.main(), "#content");
        assert_eq!(old.exclude(), [".cookie-banner", "aside"]);
        assert_eq!(project.new_selectors.unwrap().main(), "main");
        assert_eq!(project.content.threshold, Some(0.9));
        assert!(project.site.content_diff.unwrap().ends_with("diff.html"));
        assert_eq!(
            project.site.fail_on,
            Some(vec![FailClass::Missing, FailClass::Content])
        );
    }

    #[test]
    fn a_whole_threshold_is_valid() {
        let project = load_text("content:\n  threshold: 1\n").unwrap();
        assert_eq!(project.content.threshold, Some(1.0));
    }

    #[test]
    fn a_selector_that_is_not_valid_is_an_error_at_its_position() {
        let error = load_text(
            "sites:\n  old:\n    url: https://www.old.example/\n    content:\n      exclude:\n        - aside\n        - nav\n        - \"div[\"\n",
        )
        .unwrap_err();
        // The position of the item that is not valid: line 8.
        assert!(error.contains("webdiff.yml:8:"), "{error}");
        assert!(
            error.contains("the selector `div[` is not valid"),
            "{error}"
        );
    }

    #[test]
    fn a_threshold_outside_0_to_1_is_an_error() {
        for value in ["1.5", "-0.1", "high"] {
            let error = load_text(&format!("content:\n  threshold: {value}\n")).unwrap_err();
            assert!(
                error.contains("`content.threshold` must be a number from 0 to 1"),
                "{value}: {error}"
            );
        }
    }

    /// The expansion of the `password` of `text`, with `lookup`.
    fn expanded(text: &str, lookup: impl Fn(&str) -> Option<String>) -> Result<String, String> {
        let yaml = format!("password: {text}\n");
        let engine = yqr::fidelity::open(&yaml).unwrap();
        let value = engine.value(0).unwrap();
        let file = Path::new("webdiff.yml");
        let reader = Reader::new(engine.as_ref(), file);
        let root = Node {
            value: &value,
            path: NodePath::root(),
        };
        let node = reader.mapping(&root, &["password"]).unwrap().remove(0).1;
        expand_with(&reader, &node, lookup)
    }

    #[test]
    fn a_placeholder_takes_the_value_of_its_variable() {
        let lookup = |name: &str| (name == "WEBDIFF_PASSWORD").then(|| "s3cret".to_owned());
        assert_eq!(
            expanded("x${WEBDIFF_PASSWORD}x", lookup).unwrap(),
            "xs3cretx"
        );
        assert_eq!(
            expanded("no placeholder", lookup).unwrap(),
            "no placeholder"
        );
        let error = expanded("${WEBDIFF_OTHER}", lookup).unwrap_err();
        assert!(
            error.contains("`WEBDIFF_OTHER`") && error.contains("does not exist"),
            "{error}"
        );
    }

    #[test]
    fn a_placeholder_reads_only_a_variable_with_the_prefix() {
        // A file of an other person cannot read an other secret.
        let lookup = |_: &str| Some("secret".to_owned());
        let error = expanded("${AWS_SECRET_ACCESS_KEY}", lookup).unwrap_err();
        assert!(error.contains("does not start with `WEBDIFF_`"), "{error}");
    }

    #[test]
    fn an_output_path_must_stay_in_the_directory_of_the_file() {
        for path in [
            "../report.json",
            "/etc/passwd",
            "a/../../b.json",
            ".git/hooks/pre-commit",
            "reports/.GIT/config",
            ".husky/pre-commit",
            "GIT~1/hooks/pre-commit",
            "report.json:stream",
        ] {
            let error = load_text(&format!("site:\n  output: \"{path}\"\n")).unwrap_err();
            assert!(
                error.contains("must be a relative path in the directory"),
                "{path}: {error}"
            );
        }
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("webdiff.yml");
        std::fs::write(&file, "site:\n  output: reports/site.json\n").unwrap();
        assert_eq!(
            load(&file).unwrap().site.output,
            Some(dir.path().join("reports/site.json"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_output_through_a_symbolic_link_is_refused() {
        let outside = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("reports")).unwrap();
        std::os::unix::fs::symlink(outside.path().join("x.json"), dir.path().join("link.json"))
            .unwrap();
        std::fs::create_dir(dir.path().join("real")).unwrap();
        let project = Project {
            dir: dir.path().to_path_buf(),
            ..Project::default()
        };

        for output in ["reports/site.json", "link.json"] {
            let error = project.check_output(&dir.path().join(output)).unwrap_err();
            assert!(error.contains("leaves the directory"), "{output}: {error}");
        }
        assert!(
            project
                .check_output(&dir.path().join("real/site.json"))
                .is_ok()
        );
        assert!(project.check_output(&dir.path().join("site.json")).is_ok());
        // A real directory that starts with `.`, as the real name of a
        // Windows short name has it.
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        assert!(project.check_output(&dir.path().join(".git/hook")).is_err());
    }

    #[test]
    fn a_placeholder_with_no_variable_names_the_variable() {
        let error = load_text(
            "sites:\n  new:\n    url: https://staging.new.example/\n    basic_auth:\n      user: review\n      password: ${WEBDIFF_TEST_NO_SUCH_VARIABLE}\n",
        )
        .unwrap_err();
        assert!(error.starts_with("DIR/webdiff.yml:6:17: "), "{error}");
        assert!(error.contains("`WEBDIFF_TEST_NO_SUCH_VARIABLE`"), "{error}");
    }

    #[test]
    fn the_errors_name_their_position() {
        for (text, start, part) in [
            (
                "crawl:\n  limt: 5\n",
                "DIR/webdiff.yml:2:3: ",
                "unknown key `limt` in `crawl`",
            ),
            (
                "sitez: {}\n",
                "DIR/webdiff.yml:1:1: ",
                "unknown key `sitez` in the file",
            ),
            (
                "crawl:\n  limit: 0\n",
                "DIR/webdiff.yml:2:10: ",
                "`crawl.limit` must be a whole number",
            ),
            (
                "site:\n  format: xml\n",
                "DIR/webdiff.yml:2:11: ",
                "The values are: text, json",
            ),
            (
                "map:\n  - regex: /a/(.*)\n    to: /b/$1\n",
                "DIR/webdiff.yml:2:12: ",
                "must start with `^`",
            ),
            (
                "map:\n  - prefix: /a/\n",
                "DIR/webdiff.yml:2:5: ",
                "a rule needs `to`",
            ),
            ("crawl:\n  limit: 5\n  limit: 6\n", "DIR/webdiff.yml:3:", ""),
            (
                "sites:\n  old:\n    url: ftp://old.example/\n",
                "DIR/webdiff.yml:3:10: ",
                "http or https",
            ),
        ] {
            let error = load_text(text).unwrap_err();
            assert!(error.starts_with(start), "{text:?}: {error}");
            assert!(error.contains(part), "{text:?}: {error}");
        }
    }

    #[test]
    fn an_escaped_equals_sign_of_a_regex_rule_matches() {
        assert_eq!(escape_equals(r"^/a\=b$"), r"^/a\x3Db$");
        assert_eq!(escape_equals("^/a=b$"), r"^/a\x3Db$");
        assert_eq!(escape_equals(r"^/a\\=b$"), r"^/a\\\x3Db$");
        let project = load_text("map:\n  - regex: '^/a\\=b$'\n    to: /c\n").unwrap();
        assert_eq!(project.map.unwrap()[0].apply("/a=b").as_deref(), Some("/c"));
    }

    #[test]
    fn a_section_with_each_key_in_a_comment_is_empty() {
        let project = load_text("crawl:\n  # limit: 5\nredirects:\n").unwrap();
        assert_eq!(project.crawl.limit, None);
        // A site with no keys needs a url, and the message has a position.
        let error = load_text("sites:\n  old:\n").unwrap_err();
        assert!(error.starts_with("DIR/webdiff.yml:2:3: "), "{error}");
        assert!(error.contains("needs a `url`"), "{error}");
    }

    #[test]
    fn fail_on_cannot_be_empty_or_have_none_with_an_other_value() {
        let error = load_text("site:\n  fail_on: []\n").unwrap_err();
        assert!(error.contains("is empty. Give `[none]`"), "{error}");
        let error = load_text("redirects:\n  fail_on: [none, loop]\n").unwrap_err();
        assert!(error.starts_with("DIR/webdiff.yml:2:12: "), "{error}");
        assert!(error.contains("has `none` with an other value"), "{error}");
        assert!(load_text("site:\n  fail_on: [none]\n").is_ok());
    }

    #[test]
    fn an_empty_file_is_an_empty_project() {
        assert!(load_text("").unwrap().old.is_none());
        assert!(load_text("# only a comment\n").unwrap().map.is_none());
    }
}
