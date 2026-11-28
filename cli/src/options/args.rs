use crate::options::sub_command::Commands;
use clap::Parser;

/// program to crawl a website and gather valid web urls.
///
/// With no arguments, the program prints the help and exits with status 2.
/// With options but no subcommand, clap gives a usage error, also with
/// status 2 (b0007).
#[derive(Parser)]
#[clap(author, version, about, long_about = None, arg_required_else_help = true)]
pub struct Cli {
    /// Build main sub commands
    #[clap(subcommand)]
    pub command: Commands,
    /// Allow all tlds for domain.
    #[clap(short, long)]
    pub tld: bool,
    /// Write log messages to stderr. stdout keeps only the result
    #[clap(short, long)]
    pub verbose: bool,
    /// Polite crawling delay in milli seconds
    #[clap(short = 'D', long, value_name = "MS")]
    pub delay: Option<u64>,
    /// The maximum number of pages that the crawl of each site requests.
    /// With no value, there is no limit.
    #[clap(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    pub limit: Option<u32>,
    /// A regular expression of the URLs that the crawl does not request, for
    /// example `/private/`. It applies to the links and to the redirects.
    /// Give the option one time for each expression.
    #[clap(short, long, value_name = "REGEX", value_parser = parse_pattern)]
    pub blacklist_url: Vec<String>,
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
    /// The project file (f0007). By default, webdiff reads `webdiff.yml` in
    /// the current directory when it exists. An option of the command line
    /// overrides the same value of the file.
    #[clap(long, value_name = "FILE", global = true)]
    pub config: Option<std::path::PathBuf>,
    /// Do not read `webdiff.yml` in the current directory.
    #[clap(long, global = true, conflicts_with = "config")]
    pub no_config: bool,
}

/// Reads a pattern of `--blacklist-url`. It must be a valid regular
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
