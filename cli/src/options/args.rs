use crate::options::sub_command::Commands;
use clap::Parser;

/// program to crawl a website and gather valid web urls.
///
/// With no arguments, the program prints the help and exits with status 2.
/// With options but no subcommand, clap gives a usage error, also with
/// status 2 (b0007).
#[derive(Parser, Clone)]
#[clap(name = "webdiff", author, version, about, long_about = None, arg_required_else_help = true)]
pub struct Cli {
    /// Build main sub commands
    #[clap(subcommand)]
    pub command: Commands,
    /// Also crawl the other hosts of the root domain of the start host: its
    /// last two labels
    ///
    /// For `www.example.com`, this is each host that ends in `.example.com`.
    /// For `example.com`, it is `example` with each top-level domain, for
    /// example `example.de`. For `www.example.co.uk`, it is each host that
    /// ends in `.co.uk`, also the hosts of other owners. Crawl only the hosts
    /// that you may test.
    #[clap(short, long)]
    pub tld: bool,
    /// Write log messages to stderr. stdout keeps only the result
    #[clap(short, long)]
    pub verbose: bool,
    /// The wait between two requests of a crawl, in milliseconds
    #[clap(short = 'D', long, value_name = "MS")]
    pub delay: Option<u64>,
    /// The maximum number of pages that the crawl of each site requests.
    /// With no value, there is no limit.
    #[clap(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    pub limit: Option<u32>,
    /// A regular expression of the URLs that the crawl does not request, for
    /// example `/private/`. It applies to the links and to the redirects.
    /// Give the option one time for each expression. `--blacklist-url` is
    /// the old name.
    #[clap(
        short = 'b',
        long,
        alias = "blacklist-url",
        value_name = "REGEX",
        value_parser = parse_pattern
    )]
    pub exclude: Vec<String>,
    /// A regular expression of the URLs that the crawl requests: with the
    /// option, the crawl requests only the URLs that match, and the start
    /// URL. Give the option one time for each expression.
    #[clap(long, value_name = "REGEX", value_parser = parse_pattern)]
    pub include: Vec<String>,
    /// The maximum number of requests that the crawl of each site sends at
    /// the same time. The default is 16. A crawl needs 2 or more, and the
    /// redirect check 1 or more. A low value is polite to a small server,
    /// and a high value finishes a large site sooner.
    #[clap(long, value_name = "N", value_parser = clap::value_parser!(u16).range(1..))]
    pub concurrency: Option<u16>,
    /// The `User-Agent` header of each request. The default is
    /// `webdiff/<version>`.
    #[clap(long, value_name = "TEXT", value_parser = parse_user_agent)]
    pub user_agent: Option<String>,
    /// Do not respect `robots.txt`. By default, the crawl requests no URL
    /// that `robots.txt` disallows for its user agent. Use it only for a
    /// site that you operate.
    #[clap(long)]
    pub ignore_robots: bool,
    /// Also start the crawl from the URLs of `/sitemap.xml` of the start
    /// origin, so the crawl finds the pages that no link reaches.
    #[clap(long)]
    pub from_sitemap: bool,
    /// An HTTP header for each request, as `Name: value`, for example
    /// `X-Debug: 1`. Give the option one time for each header. With an
    /// `Authorization` or a `Cookie` header, the crawl stays on the origin of
    /// its start URL. Such a header goes only to the new site, and an other
    /// header goes to both sites.
    #[clap(short = 'H', long = "header", value_name = "NAME: VALUE", value_parser = super::access::Secret(super::access::parse_header))]
    pub headers: Vec<super::access::Header>,
    /// A cookie for each request to the new site, as `name=value`. Give the
    /// option one time for each cookie. With a cookie, the crawl stays on
    /// the origin of its start URL.
    #[clap(long = "cookie", value_name = "NAME=VALUE", value_parser = super::access::Secret(super::access::parse_cookie))]
    pub cookies: Vec<String>,
    /// An HTTP header for each request to the old site, as `Name: value`.
    /// The old site of a CMS migration often needs other credentials than
    /// the new site. It replaces a `--header` with the same name. Give the
    /// option one time for each header.
    #[clap(long = "old-header", value_name = "NAME: VALUE", value_parser = super::access::Secret(super::access::parse_header))]
    pub old_headers: Vec<super::access::Header>,
    /// A cookie for each request to the old site, as `name=value`. Give the
    /// option one time for each cookie.
    #[clap(long = "old-cookie", value_name = "NAME=VALUE", value_parser = super::access::Secret(super::access::parse_cookie))]
    pub old_cookies: Vec<String>,
    /// The address of a host with no DNS entry, as in curl, for example
    /// `staging.example:443:10.0.0.5`. The address applies to each port of
    /// the host. Give the option one time for each host.
    #[clap(long, value_name = "HOST:PORT:ADDRESS", value_parser = super::access::parse_resolve)]
    pub resolve: Vec<super::access::Resolve>,
    /// The maximum number of path segments in a URL that the crawl requests.
    /// `--depth 2` crawls `/blog/post.html`, but not `/blog/2024/post.html`.
    /// The crawl always requests the start URL. 0 means no limit. With no
    /// value, the limit is 25.
    #[clap(short, long, value_name = "N")]
    pub depth: Option<usize>,
    /// Accept a TLS certificate that is not valid, for example the
    /// self-signed certificate of a staging host. It applies to both sites.
    /// This disables a security check, so use it only for sites that you
    /// trust.
    #[clap(short, long)]
    pub accept_invalid_certs: bool,
    /// The project file (f0007), for example `webdiff.yml`. webdiff reads no
    /// project file with no `--config`. An option of the command line
    /// overrides the same value of the file.
    #[clap(long, value_name = "FILE", global = true)]
    pub config: Option<std::path::PathBuf>,
}

/// Reads the value of `--user-agent`: a text that is a valid value of an
/// HTTP header, with no control character.
///
/// # Errors
///
/// Returns a message for clap when the text is not a valid header value.
pub fn parse_user_agent(text: &str) -> Result<String, String> {
    webdiff::reqwest::header::HeaderValue::from_str(text)
        .map(|_| text.to_owned())
        .map_err(|_| {
            "not a valid value of an HTTP header: it must have no control character".to_owned()
        })
}

/// Reads a pattern of `--exclude` or `--include`. It must be a valid regular
/// expression of the `regex` crate.
fn parse_pattern(text: &str) -> Result<String, String> {
    regex::Regex::new(text)
        .map(|_| text.to_owned())
        .map_err(|error| format!("not a valid regular expression: {error}"))
}

#[cfg(test)]
mod tests {
    use super::Cli;
    use clap::CommandFactory;

    /// clap checks the definition of each command and option, for example
    /// that two options do not use the same short flag (b0003). A debug
    /// build does this check at startup and panics on a defect.
    #[test]
    fn the_command_line_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
