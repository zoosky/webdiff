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

mod reader;

use std::path::{Path, PathBuf};

use clap::ValueEnum;
use webdiff::inventory::MapRule;
use webdiff::url::Url;
use yqr::fidelity::Path as NodePath;

use crate::options::sub_command::{FailClass, Format, RedirectClass};
use reader::{Node, Reader};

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
    /// The mapping rules, in order.
    pub map: Option<Vec<MapRule>>,
    /// The crawl settings.
    pub crawl: Crawl,
    /// The settings of `webdiff site`.
    pub site: SiteSection,
    /// The settings of `webdiff redirects`.
    pub redirects: RedirectsSection,
}

/// The `crawl` section: the global crawl options.
#[derive(Debug, Default)]
pub struct Crawl {
    /// `--limit`.
    pub limit: Option<u32>,
    /// `--delay`, in milliseconds.
    pub delay_ms: Option<u64>,
    /// `--depth`.
    pub depth: Option<usize>,
    /// `--tld`.
    pub tld: Option<bool>,
    /// `--blacklist-url`, one regular expression for each item.
    pub exclude: Option<Vec<String>>,
    /// `--accept-invalid-certs`.
    pub accept_invalid_certs: Option<bool>,
}

/// The `site` section: the options of `webdiff site`.
#[derive(Debug, Default)]
pub struct SiteSection {
    /// `--strict-trailing-slash`.
    pub strict_trailing_slash: Option<bool>,
    /// `--format`.
    pub format: Option<Format>,
    /// `--output`, in the directory of the project file.
    pub output: Option<PathBuf>,
    /// `--fail-on`.
    pub fail_on: Option<Vec<FailClass>>,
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

impl Project {
    /// Gives `cli` the values of the `crawl` section that its options do
    /// not set. A flag of the command line can only turn a switch on, so
    /// `tld: true` in the file stays on.
    pub fn apply_crawl(&self, cli: &mut crate::options::Cli) {
        cli.limit = cli.limit.or(self.crawl.limit);
        cli.delay = cli.delay.or(self.crawl.delay_ms);
        cli.depth = cli.depth.or(self.crawl.depth);
        cli.tld |= self.crawl.tld.unwrap_or(false);
        cli.accept_invalid_certs |= self.crawl.accept_invalid_certs.unwrap_or(false);
        if cli.blacklist_url.is_empty()
            && let Some(exclude) = &self.crawl.exclude
        {
            cli.blacklist_url.clone_from(exclude);
        }
    }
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
    for output in [&mut project.site.output, &mut project.redirects.output] {
        if let Some(relative) = output.take() {
            *output = Some(dir.join(relative));
        }
    }
    // A source path of the file is relative to the directory of the file
    // too, and it must stay in it, as an output must.
    if let Some(from) = &project.redirects.from
        && !from.starts_with("http://")
        && !from.starts_with("https://")
    {
        let path = dir.join(from);
        project.check_output(&path)?;
        project.redirects.from = Some(path.display().to_string());
    }
    Ok(project)
}

/// The project of the root mapping.
fn read_project(reader: &Reader<'_>, root: &Node<'_>) -> Result<Project, String> {
    let mut project = Project::default();
    for (key, node) in reader.mapping(root, &["sites", "map", "crawl", "site", "redirects"])? {
        match key {
            "sites" => {
                for (site, node) in reader.mapping(&node, &["old", "new"])? {
                    let url = read_site(reader, &node)?;
                    if site == "old" {
                        project.old = Some(url);
                    } else {
                        project.new = Some(url);
                    }
                }
            }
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

/// One site: its `url`, with the credentials of its `basic_auth`.
fn read_site(reader: &Reader<'_>, node: &Node<'_>) -> Result<Url, String> {
    let mut url = None;
    let mut auth = None;
    for (key, node) in reader.mapping(node, &["url", "basic_auth"])? {
        if key == "url" {
            url = Some((read_url(reader, &node)?, node));
        } else {
            let mut user = None;
            let mut password = None;
            for (key, value) in reader.mapping(&node, &["user", "password"])? {
                let text = expand(reader, &value)?;
                if key == "user" {
                    user = Some(text);
                } else {
                    password = Some(text);
                }
            }
            auth = Some((user, password, node));
        }
    }
    let Some((mut url, url_node)) = url else {
        return Err(reader.error(
            &node.path,
            &format!("`{}` needs a `url`", Reader::name(&node.path)),
        ));
    };
    if let Some((user, password, auth_node)) = auth {
        if !url.username().is_empty() || url.password().is_some() {
            return Err(reader.error(
                &url_node.path,
                "the URL has a user name, and the site has basic_auth too. Give the credentials one time",
            ));
        }
        let Some(user) = user else {
            return Err(reader.error(&auth_node.path, "`basic_auth` needs a `user`"));
        };
        // A URL of http or https can have credentials, so these calls do
        // not fail.
        let _ = url.set_username(&user);
        let _ = url.set_password(password.as_deref());
    }
    Ok(url)
}

/// An `http` or `https` URL.
fn read_url(reader: &Reader<'_>, node: &Node<'_>) -> Result<Url, String> {
    let text = reader.string(node)?;
    Url::parse(text)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
        .ok_or_else(|| {
            reader.error(
                &node.path,
                &format!(
                    "`{}` must be an http or https URL",
                    Reader::name(&node.path)
                ),
            )
        })
}

/// One mapping rule: `prefix` or `regex`, and `to`.
fn read_rule(reader: &Reader<'_>, node: &Node<'_>) -> Result<MapRule, String> {
    let mut prefix = None;
    let mut regex = None;
    let mut to = None;
    for (key, value) in reader.mapping(node, &["prefix", "regex", "to"])? {
        let text = reader.string(&value)?.to_owned();
        match key {
            "prefix" => prefix = Some((text, value)),
            "regex" => regex = Some((text, value)),
            _ => to = Some(text),
        }
    }
    let Some(to) = to else {
        return Err(reader.error(&node.path, "a rule needs `to`"));
    };
    let from = match (prefix, regex) {
        (Some((prefix, value)), None) => {
            if !prefix.starts_with('/') || prefix.contains('=') {
                return Err(reader.error(
                    &value.path,
                    "a prefix must start with `/`, and it cannot have `=`",
                ));
            }
            prefix
        }
        (None, Some((regex, value))) => {
            if !regex.starts_with('^') {
                return Err(reader.error(&value.path, "a regular expression must start with `^`"));
            }
            // `\x3D` is `=` in a regular expression, so the first `=` of the
            // text form separates FROM and TO.
            escape_equals(&regex)
        }
        _ => return Err(reader.error(&node.path, "a rule needs `prefix` or `regex`, but not both")),
    };
    format!("{from}={to}")
        .parse::<MapRule>()
        .map_err(|error| reader.error(&node.path, &error.to_string()))
}

/// The `crawl` section.
fn read_crawl(reader: &Reader<'_>, node: &Node<'_>) -> Result<Crawl, String> {
    let mut crawl = Crawl::default();
    let keys = [
        "limit",
        "delay_ms",
        "depth",
        "tld",
        "exclude",
        "accept_invalid_certs",
    ];
    for (key, value) in reader.mapping(node, &keys)? {
        match key {
            "limit" => crawl.limit = Some(to_u32(reader.number(&value, 1, i64::from(u32::MAX))?)),
            "delay_ms" => crawl.delay_ms = Some(to_u64(reader.number(&value, 0, i64::MAX)?)),
            "depth" => {
                crawl.depth = Some(to_usize(reader.number(&value, 0, i64::from(u32::MAX))?))
            }
            "tld" => crawl.tld = Some(reader.boolean(&value)?),
            "exclude" => {
                let patterns = reader.strings(&value)?;
                if let Some(index) = patterns
                    .iter()
                    .position(|pattern| regex::Regex::new(pattern).is_err())
                {
                    return Err(reader.error(
                        &value.path.child(yqr::fidelity::PathSeg::Index(index)),
                        "the pattern is not a valid regular expression",
                    ));
                }
                crawl.exclude = Some(patterns);
            }
            _ => crawl.accept_invalid_certs = Some(reader.boolean(&value)?),
        }
    }
    Ok(crawl)
}

/// The `site` section.
fn read_site_section(reader: &Reader<'_>, node: &Node<'_>) -> Result<SiteSection, String> {
    let mut section = SiteSection::default();
    for (key, value) in reader.mapping(
        node,
        &["strict_trailing_slash", "format", "output", "fail_on"],
    )? {
        match key {
            "strict_trailing_slash" => {
                section.strict_trailing_slash = Some(reader.boolean(&value)?)
            }
            "format" => section.format = Some(choice(reader, &value)?),
            "output" => section.output = Some(read_output(reader, &value)?),
            _ => section.fail_on = Some(fail_on(reader, &value, FailClass::None)?),
        }
    }
    Ok(section)
}

/// An `output` path of the file: a relative path with no `..`, and with no
/// part that starts with `.`. The file can come from an other person, so it
/// cannot write the report over an other file of the user, for example
/// `~/.ssh/authorized_keys`, or over a git hook in `.git/hooks/`, which git
/// runs. [`load`] puts the path in the directory of the project file, and
/// [`Project::check_output`] checks its real directory before the write.
fn read_output(reader: &Reader<'_>, node: &Node<'_>) -> Result<PathBuf, String> {
    let path = PathBuf::from(reader.string(node)?);
    // `~` and `:` also stop a Windows short name, for example `GIT~1` for
    // `.git`, and an NTFS alternate data stream, `name:stream`.
    let safe = path.components().all(|part| match part {
        std::path::Component::Normal(name) => {
            let name = name.to_string_lossy();
            !name.starts_with('.') && !name.contains(['~', ':'])
        }
        std::path::Component::CurDir => true,
        _ => false,
    });
    if path.as_os_str().is_empty() || !safe {
        return Err(reader.error(
            &node.path,
            &format!(
                "`{}` must be a relative path in the directory of the project file, with no `..`, no part that starts with `.`, and no `~` or `:`",
                Reader::name(&node.path)
            ),
        ));
    }
    Ok(path)
}

/// The `redirects.from` of the file: an `http` or `https` URL, or a path
/// with the limits of an `output` (see [`read_output`]). A source file is
/// printed in an error message, so the file cannot name a file of the user
/// outside its directory, for example `/proc/self/environ`. [`load`] puts
/// the path in the directory of the project file.
fn read_from(reader: &Reader<'_>, node: &Node<'_>) -> Result<String, String> {
    let text = reader.string(node)?;
    if webdiff::url::Url::parse(text).is_ok_and(|url| matches!(url.scheme(), "http" | "https")) {
        return Ok(text.to_owned());
    }
    read_output(reader, node).map(|path| path.display().to_string())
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
}

/// The `redirects` section.
fn read_redirects(reader: &Reader<'_>, node: &Node<'_>) -> Result<RedirectsSection, String> {
    let mut section = RedirectsSection::default();
    let keys = [
        "from",
        "host",
        "target",
        "max_redirects",
        "strict_trailing_slash",
        "format",
        "output",
        "fail_on",
    ];
    for (key, value) in reader.mapping(node, &keys)? {
        match key {
            "from" => section.from = Some(read_from(reader, &value)?),
            "host" => section.host = Some(read_url(reader, &value)?),
            "target" => section.target = Some(read_url(reader, &value)?),
            "max_redirects" => {
                section.max_redirects = Some(to_usize(reader.number(&value, 0, 100)?))
            }
            "strict_trailing_slash" => {
                section.strict_trailing_slash = Some(reader.boolean(&value)?)
            }
            "format" => section.format = Some(choice(reader, &value)?),
            "output" => section.output = Some(read_output(reader, &value)?),
            _ => section.fail_on = Some(fail_on(reader, &value, RedirectClass::None)?),
        }
    }
    Ok(section)
}

/// A value of the choices of `T`, as the CLI names them, for example `json`.
fn choice<T: ValueEnum>(reader: &Reader<'_>, node: &Node<'_>) -> Result<T, String> {
    let text = reader.string(node)?;
    T::from_str(text, false).map_err(|_| {
        let names: Vec<String> = T::value_variants()
            .iter()
            .filter_map(|variant| {
                variant
                    .to_possible_value()
                    .map(|value| value.get_name().to_owned())
            })
            .collect();
        reader.error(
            &node.path,
            &format!(
                "`{text}` is not a value of `{}`. The values are: {}",
                Reader::name(&node.path),
                names.join(", ")
            ),
        )
    })
}

/// The `fail_on` list at `node`: not empty, and `none` only alone. `none`
/// is the value of `none`.
///
/// # Errors
///
/// Returns a message with the position for an empty list, for `none` with
/// an other value, and for an unknown value.
fn fail_on<T: ValueEnum + PartialEq>(
    reader: &Reader<'_>,
    node: &Node<'_>,
    none: T,
) -> Result<Vec<T>, String> {
    let values: Vec<T> = choices(reader, node)?;
    if values.is_empty() {
        return Err(reader.error(
            &node.path,
            &format!(
                "`{}` is empty. Give `[none]` for no exit status 1",
                Reader::name(&node.path)
            ),
        ));
    }
    if values.contains(&none) && values.len() > 1 {
        return Err(reader.error(
            &node.path,
            &format!(
                "`{}` has `none` with an other value",
                Reader::name(&node.path)
            ),
        ));
    }
    Ok(values)
}

/// `regex` with each `=` as `\x3D`, an escaped `\=` too, so the first `=`
/// of the text form of a rule separates FROM and TO. An escaped backslash
/// `\\` stays as it is.
fn escape_equals(regex: &str) -> String {
    let mut escaped = String::with_capacity(regex.len());
    let mut chars = regex.chars();
    while let Some(char) = chars.next() {
        match char {
            '\\' => match chars.next() {
                Some('=') => escaped.push_str(r"\x3D"),
                Some(next) => {
                    escaped.push('\\');
                    escaped.push(next);
                }
                None => escaped.push('\\'),
            },
            '=' => escaped.push_str(r"\x3D"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// The list of choices at `node`.
fn choices<T: ValueEnum>(reader: &Reader<'_>, node: &Node<'_>) -> Result<Vec<T>, String> {
    reader
        .sequence(node)?
        .iter()
        .map(|item| choice(reader, item))
        .collect()
}

/// The start of the name of each environment variable that a placeholder
/// can read. webdiff reads `webdiff.yml` of the current directory with no
/// flag, also in a repository of an other person. With no prefix, such a
/// file could send each secret of the environment, for example
/// `${AWS_SECRET_ACCESS_KEY}`, to a URL of its choice.
const VARIABLE_PREFIX: &str = "WEBDIFF_";

/// The string at `node`, with each `${NAME}` replaced by the environment
/// variable `NAME`. A secret comes from the environment, never from the
/// file.
///
/// # Errors
///
/// Returns a message that names the variable when it does not exist or
/// does not start with [`VARIABLE_PREFIX`], and a message for a `${` with
/// no `}`.
fn expand(reader: &Reader<'_>, node: &Node<'_>) -> Result<String, String> {
    expand_with(reader, node, |name| std::env::var(name).ok())
}

/// [`expand`] with `lookup` for the values of the variables, for the tests.
fn expand_with(
    reader: &Reader<'_>,
    node: &Node<'_>,
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<String, String> {
    let text = reader.string(node)?;
    let mut expanded = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        expanded.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else {
            return Err(reader.error(&node.path, "a placeholder `${` has no `}`"));
        };
        let name = &after[..end];
        if !name.starts_with(VARIABLE_PREFIX) {
            return Err(reader.error(
                &node.path,
                &format!(
                    "the placeholder `${{{name}}}` names a variable that does not start with `{VARIABLE_PREFIX}`. A placeholder can read only those"
                ),
            ));
        }
        let value = lookup(name).ok_or_else(|| {
            reader.error(
                &node.path,
                &format!("the environment variable `{name}` of the placeholder `${{{name}}}` does not exist"),
            )
        })?;
        expanded.push_str(&value);
        rest = &after[end + 1..];
    }
    expanded.push_str(rest);
    Ok(expanded)
}

/// `value` as `u32`. The reader checked the range.
fn to_u32(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// `value` as `u64`. The reader checked the range.
fn to_u64(value: i64) -> u64 {
    u64::try_from(value).unwrap_or_default()
}

/// `value` as `usize`. The reader checked the range.
fn to_usize(value: i64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The project of `text`, from a temporary file `webdiff.yml`.
    fn load_text(text: &str) -> Result<Project, String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("webdiff.yml");
        std::fs::write(&path, text).unwrap();
        load(&path).map_err(|error| error.replace(&dir.path().display().to_string(), "DIR"))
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
        assert_eq!(project.site.format, Some(Format::Json));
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
