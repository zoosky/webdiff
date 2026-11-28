/// The crawl configuration of a website.
#[derive(Debug, Default, Clone)]
pub struct Configuration {
    /// Allow all top-level domains of the domain.
    pub tld: bool,
    /// The polite crawl delay between requests, in milliseconds.
    pub delay: u64,
}

impl Configuration {
    /// A crawl configuration with the default values: no top-level domain
    /// detection and no delay.
    pub fn new() -> Self {
        Self::default()
    }

    /// Include tld detection.
    pub fn with_tld(&mut self, tld: bool) -> &mut Self {
        self.tld = tld;
        self
    }

    /// Delay between request as ms.
    pub fn with_delay(&mut self, delay: u64) -> &mut Self {
        self.delay = delay;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setters_change_the_configuration() {
        let mut config = Configuration::new();
        assert!(!config.tld);
        assert_eq!(config.delay, 0);

        config.with_tld(true).with_delay(250);
        assert!(config.tld);
        assert_eq!(config.delay, 250);
    }
}
