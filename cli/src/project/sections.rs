//! The readers of the sections of the project file (f0007): `sites`, `map`,
//! `crawl`, `content`, `site`, and `redirects`. Each reader checks the keys
//! and the types of its section, and gives an error with the position of the
//! node.

use std::path::PathBuf;

use clap::ValueEnum;
use webdiff::content::Selectors;
use webdiff::inventory::MapRule;
use webdiff::url::Url;

use super::reader::{Node, Reader};
use super::{ContentSection, Crawl, RedirectsSection, SiteSection};
use crate::options::access;
use crate::options::sub_command::{FailClass, RedirectClass};

/// One site: its `url`, with the credentials of its `basic_auth`, its
/// `crawl` section, which overrides the `crawl` section of the file for this
/// site (f0008), and its `content` section (f0010).
pub(super) fn read_site(
    reader: &Reader<'_>,
    node: &Node<'_>,
) -> Result<(Url, Crawl, Option<Selectors>), String> {
    let mut url = None;
    let mut auth = None;
    let mut crawl = Crawl::default();
    let mut selectors = None;
    for (key, node) in reader.mapping(node, &["url", "basic_auth", "crawl", "content"])? {
        if key == "url" {
            url = Some((read_url(reader, &node)?, node));
        } else if key == "crawl" {
            crawl = read_crawl(reader, &node)?;
        } else if key == "content" {
            selectors = Some(read_selectors(reader, &node)?);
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
        // not fail. The `url` crate does not encode `%`, and a reader of the
        // URL decodes it. So `%` is encoded first, and `ab%41c` stays
        // `ab%41c`.
        let _ = url.set_username(&user.replace('%', "%25"));
        let _ = url.set_password(
            password
                .map(|password| password.replace('%', "%25"))
                .as_deref(),
        );
    }
    Ok((url, crawl, selectors))
}

/// The `content` section of a site: the selectors of its main text (f0010),
/// `main_selector` and `exclude`. A selector that is not valid is an error at
/// its position in the file.
pub(super) fn read_selectors(reader: &Reader<'_>, node: &Node<'_>) -> Result<Selectors, String> {
    let mut selectors = Selectors::default();
    let mut exclude = None;
    for (key, value) in reader.mapping(node, &["main_selector", "exclude"])? {
        if key == "main_selector" {
            selectors = Selectors::new(reader.string(&value)?)
                .map_err(|error| reader.error(&value.path, &error.to_string()))?;
        } else {
            exclude = Some((reader.strings(&value)?, value));
        }
    }
    match exclude {
        Some((patterns, value)) => selectors
            .with_exclude(&patterns)
            .map_err(|error| reader.error(&value.path, &error.to_string())),
        None => Ok(selectors),
    }
}

/// The `content` section of the file: the threshold of a `changed` page
/// pair (f0010).
pub(super) fn read_content(reader: &Reader<'_>, node: &Node<'_>) -> Result<ContentSection, String> {
    let mut section = ContentSection::default();
    for (_, value) in reader.mapping(node, &["threshold"])? {
        section.threshold = Some(reader.fraction(&value)?);
    }
    Ok(section)
}

/// An `http` or `https` URL.
pub(super) fn read_url(reader: &Reader<'_>, node: &Node<'_>) -> Result<Url, String> {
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
pub(super) fn read_rule(reader: &Reader<'_>, node: &Node<'_>) -> Result<MapRule, String> {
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
pub(super) fn read_crawl(reader: &Reader<'_>, node: &Node<'_>) -> Result<Crawl, String> {
    let mut crawl = Crawl::default();
    let keys = [
        "limit",
        "delay_ms",
        "depth",
        "tld",
        "exclude",
        "include",
        "accept_invalid_certs",
        "concurrency",
        "user_agent",
        "ignore_robots",
        "from_sitemap",
        "headers",
        "cookie",
        "resolve",
    ];
    for (key, value) in reader.mapping(node, &keys)? {
        match key {
            "limit" => crawl.limit = Some(to_u32(reader.number(&value, 1, i64::from(u32::MAX))?)),
            "delay_ms" => crawl.delay_ms = Some(to_u64(reader.number(&value, 0, i64::MAX)?)),
            "depth" => {
                crawl.depth = Some(to_usize(reader.number(&value, 0, i64::from(u32::MAX))?))
            }
            "tld" => crawl.tld = Some(reader.boolean(&value)?),
            "exclude" => crawl.exclude = Some(patterns(reader, &value)?),
            "include" => crawl.include = Some(patterns(reader, &value)?),
            "concurrency" => {
                crawl.concurrency = Some(
                    u16::try_from(reader.number(&value, 1, i64::from(u16::MAX))?)
                        .unwrap_or(u16::MAX),
                )
            }
            "user_agent" => {
                let text = reader.string(&value)?;
                crate::options::args::parse_user_agent(text).map_err(|reason| {
                    reader.error(
                        &value.path,
                        &format!("`{}` is {reason}", Reader::name(&value.path)),
                    )
                })?;
                crawl.user_agent = Some(text.to_owned());
            }
            "ignore_robots" => crawl.ignore_robots = Some(reader.boolean(&value)?),
            "from_sitemap" => crawl.from_sitemap = Some(reader.boolean(&value)?),
            "headers" => {
                let mut headers = Vec::new();
                for (name, value) in reader.entries(&value)? {
                    let text = expand(reader, &value)?;
                    let header = access::header(name, &text)
                        .map_err(|reason| reader.error(&value.path, &reason))?;
                    headers.push(header);
                }
                crawl.headers = Some(headers);
            }
            "cookie" => {
                let mut cookies = Vec::new();
                for item in reader.sequence(&value)? {
                    let text = expand(reader, &item)?;
                    access::parse_cookie(&text)
                        .map_err(|reason| reader.error(&item.path, &reason))?;
                    cookies.push(text);
                }
                crawl.cookie = Some(cookies);
            }
            "resolve" => {
                let mut entries = Vec::new();
                for item in reader.sequence(&value)? {
                    let entry = access::parse_resolve(reader.string(&item)?)
                        .map_err(|reason| reader.error(&item.path, &reason))?;
                    entries.push(entry);
                }
                crawl.resolve = Some(entries);
            }
            _ => crawl.accept_invalid_certs = Some(reader.boolean(&value)?),
        }
    }
    Ok(crawl)
}

/// A list of regular expressions at `node`.
///
/// # Errors
///
/// Returns a message with the position of the first pattern that is not a
/// valid regular expression.
pub(super) fn patterns(reader: &Reader<'_>, node: &Node<'_>) -> Result<Vec<String>, String> {
    let patterns = reader.strings(node)?;
    if let Some(index) = patterns
        .iter()
        .position(|pattern| regex::Regex::new(pattern).is_err())
    {
        return Err(reader.error(
            &node.path.child(yqr::fidelity::PathSeg::Index(index)),
            "the pattern is not a valid regular expression",
        ));
    }
    Ok(patterns)
}

/// The `site` section.
pub(super) fn read_site_section(
    reader: &Reader<'_>,
    node: &Node<'_>,
) -> Result<SiteSection, String> {
    let mut section = SiteSection::default();
    for (key, value) in reader.mapping(
        node,
        &[
            "strict_trailing_slash",
            "format",
            "output",
            "content_diff",
            "fail_on",
        ],
    )? {
        match key {
            "strict_trailing_slash" => {
                section.strict_trailing_slash = Some(reader.boolean(&value)?)
            }
            "format" => section.format = Some(choice(reader, &value)?),
            "output" => section.output = Some(read_output(reader, &value)?),
            "content_diff" => section.content_diff = Some(read_output(reader, &value)?),
            _ => section.fail_on = Some(fail_on(reader, &value, FailClass::None)?),
        }
    }
    Ok(section)
}

/// An `output` path of the file: a relative path with no `..`, and with no
/// part that starts with `.`. The file can come from an other person, so it
/// cannot write the report over an other file of the user, for example
/// `~/.ssh/authorized_keys`, or over a git hook in `.git/hooks/`, which git
/// runs. [`super::load`] puts the path in the directory of the project file, and
/// [`super::Project::check_output`] checks its real directory before the write.
pub(super) fn read_output(reader: &Reader<'_>, node: &Node<'_>) -> Result<PathBuf, String> {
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
/// outside its directory, for example `/proc/self/environ`. [`super::load`] puts
/// the path in the directory of the project file.
pub(super) fn read_from(reader: &Reader<'_>, node: &Node<'_>) -> Result<String, String> {
    let text = reader.string(node)?;
    if webdiff::url::Url::parse(text).is_ok_and(|url| matches!(url.scheme(), "http" | "https")) {
        return Ok(text.to_owned());
    }
    read_output(reader, node).map(|path| path.display().to_string())
}

/// The `redirects` section.
pub(super) fn read_redirects(
    reader: &Reader<'_>,
    node: &Node<'_>,
) -> Result<RedirectsSection, String> {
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
pub(super) fn choice<T: ValueEnum>(reader: &Reader<'_>, node: &Node<'_>) -> Result<T, String> {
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
pub(super) fn fail_on<T: ValueEnum + PartialEq>(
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
pub(super) fn escape_equals(regex: &str) -> String {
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
pub(super) fn choices<T: ValueEnum>(
    reader: &Reader<'_>,
    node: &Node<'_>,
) -> Result<Vec<T>, String> {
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
pub(super) const VARIABLE_PREFIX: &str = "WEBDIFF_";

/// The string at `node`, with each `${NAME}` replaced by the environment
/// variable `NAME`. A secret comes from the environment, never from the
/// file.
///
/// # Errors
///
/// Returns a message that names the variable when it does not exist or
/// does not start with [`VARIABLE_PREFIX`], and a message for a `${` with
/// no `}`.
pub(super) fn expand(reader: &Reader<'_>, node: &Node<'_>) -> Result<String, String> {
    expand_with(reader, node, |name| std::env::var(name).ok())
}

/// [`expand`] with `lookup` for the values of the variables, for the tests.
pub(super) fn expand_with(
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
pub(super) fn to_u32(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// `value` as `u64`. The reader checked the range.
pub(super) fn to_u64(value: i64) -> u64 {
    u64::try_from(value).unwrap_or_default()
}

/// `value` as `usize`. The reader checked the range.
pub(super) fn to_usize(value: i64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}
