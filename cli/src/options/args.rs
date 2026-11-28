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
    #[clap(short = 'D', long)]
    pub delay: Option<u64>,
    /// The max pages allowed to crawl.
    #[clap(long)]
    pub limit: Option<u32>,
    /// Comma seperated string list of pages to not crawl or regex with feature enabled
    #[clap(short, long)]
    pub blacklist_url: Option<String>,
    /// The crawl depth limits.
    #[clap(short, long)]
    pub depth: Option<usize>,
    /// Dangerously accept invalid certficates
    #[clap(short, long)]
    pub accept_invalid_certs: bool,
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
