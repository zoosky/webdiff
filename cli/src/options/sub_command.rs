use clap::Subcommand;

#[derive(Subcommand)]
pub enum Commands {
    /// compare two pages html markup or visual diff.
    Page {
        /// URL of the first page
        #[clap(short, long)]
        url1: String,
        /// URL of the second page
        #[clap(short, long)]
        url2: String,
    },
    /// Scrape the website extracting html and links.
    Website {
        /// stdout all pages links crawled
        #[clap(short, long)]
        domain1: String,
        /// stdout all pages html crawled
        #[clap(long)]
        domain2: String,
    },
}
