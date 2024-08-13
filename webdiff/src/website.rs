use crate::configuration::{self, Configuration};
use crate::page::Page;
use crate::utils::log;
use crate::CaseInsensitiveString;
use crate::Client;
use spider::tokio;
use spider::website::Website;
use std::collections::HashSet;
use std::sync::Arc;
use tokio::{
    runtime::Handle,
    sync::{broadcast, Semaphore},
    task,
    task::JoinSet,
    time::Interval,
};
use tokio_stream::StreamExt;
use url::Url;

/// the active status of the crawl.
#[derive(Debug, Clone, Default, PartialEq, Eq, strum::EnumString, strum::Display)]
pub enum CrawlStatus {
    /// The crawl did not start yet.
    #[default]
    Start,
    /// The crawl is idle and has completed.
    Idle,
    /// The crawl is active.
    Active,
    /// The crawl blocked from network ratelimit, firewall, etc.
    Blocked,
    /// The initial request ran without returning html.
    Empty,
    /// The URL of the website is invalid. Crawl cannot commence.
    Invalid,
}
#[derive(Debug, Clone, Default)]
pub struct Website {
    /// Configuration properties for website.
    pub configuration: Box<Configuration>,
    /// All URLs visited.
    links_visited: Box<HashSet<CaseInsensitiveString>>,
    /// Extra links to crawl.
    extra_links: Box<HashSet<CaseInsensitiveString>>,
    /// Pages visited.
    pages: Option<Box<Vec<Page>>>,

    /// Base url of the crawl.
    url: Box<CaseInsensitiveString>,
    /// The domain url parsed.
    domain_parsed: Option<Box<Url>>,

    /// The status of the active crawl.
    status: CrawlStatus,
    /// Set the crawl ID to track. This allows explicit targeting for shutdown, pause, and etc.
    #[cfg(feature = "control")]
    pub crawl_id: Box<String>,
    /// The website was manually stopped.
    shutdown: bool,
    /// The request client. Stored for re-use between runs.
    client: Option<Client>,
}

impl Website {
    /// Initialize Website object with a start link to crawl.
    pub fn new(url: &str) -> Self {
        let url = if url.starts_with(' ') || url.ends_with(' ') {
            url.trim()
        } else {
            url
        };
        let url: Box<CaseInsensitiveString> = if url.starts_with("http") {
            CaseInsensitiveString::new(&url).into()
        } else {
            CaseInsensitiveString::new(&string_concat!("https://", url)).into()
        };
        Self {
            configuration: Configuration::new().into(),
            links_visited: Box::new(HashSet::new()),
            pages: None,

            status: CrawlStatus::Start,
            shutdown: false,
            domain_parsed: match url::Url::parse(url.inner()) {
                Ok(u) => Some(Box::new(crate::page::convert_abs_path(&u, "/"))),
                _ => None,
            },
            url,
            ..Default::default()
        }
    }

    /// Set the url of the website to re-use configuration and data.
    pub fn set_url(&mut self, url: &str) -> &mut Self {
        let url = if url.starts_with(' ') || url.ends_with(' ') {
            url.trim()
        } else {
            url
        };
        let domain: Box<CaseInsensitiveString> = if url.starts_with("http") {
            CaseInsensitiveString::new(&url).into()
        } else {
            CaseInsensitiveString::new(&string_concat!("https://", url)).into()
        };
        self.domain_parsed = match url::Url::parse(domain.inner()) {
            Ok(u) => Some(Box::new(crate::page::convert_abs_path(&u, "/"))),
            _ => None,
        };
        self.url = domain;
        self
    }
    /// Include tld detection.
    pub fn with_tld(&mut self, tld: bool) -> &mut Self {
        self.configuration.with_tld(tld);
        self
    }

    /// Delay between request as ms.
    pub fn with_delay(&mut self, delay: u64) -> &mut Self {
        self.configuration.with_delay(delay);
        self
    }

    /// Build the website configuration when using with_builder.
    #[cfg(not(feature = "napi"))]
    pub fn build(&self) -> Result<Self, std::io::Error> {
        if self.domain_parsed.is_none() {
            Err(std::io::ErrorKind::NotFound.into())
        } else {
            Ok(self.to_owned())
        }
    }
    /// Start to crawl website with async concurrency.
    pub async fn crawl(&mut self) {
        let mut website: Website = self;

        website.crawl().await;

        let links = website.get_links();

        for link in links {
            println!("- {:?}", link.as_ref());
        }
    }
}
