use crate::Error;
#[cfg(any(feature = "rest-core", feature = "scim"))]
use crate::{Client, Endpoint};
#[cfg(feature = "events")]
use crate::{EventsClient, Region};
use reqwest::header::HeaderValue;
use std::time::Duration;

/// Transport settings shared by REST, SCIM and Events clients.
#[derive(Clone)]
pub struct ClientConfig {
    pub(crate) timeout: Duration,
    pub(crate) agent: HeaderValue,
    pub(crate) retry: Retry,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Retry {
    pub attempts: u8,
    pub max_delay: Duration,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            agent: HeaderValue::from_static(concat!("pagerduty-sdk/", env!("CARGO_PKG_VERSION"))),
            retry: Retry::default(),
        }
    }
}

impl ClientConfig {
    /// Set the timeout per attempt.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Set a nonempty HTTP User-Agent. Do not include secrets.
    pub fn user_agent(mut self, agent: &str) -> Result<Self, Error> {
        if agent.trim().is_empty() {
            return Err(Error::InvalidConfig);
        }
        self.agent = HeaderValue::from_str(agent).map_err(|_| Error::InvalidConfig)?;
        Ok(self)
    }

    /// Retry GET requests on 429 and 503. A longer server delay stops retries.
    /// Defaults to zero retries. Writes are never retried.
    pub fn read_retries(mut self, attempts: u8, max_delay: Duration) -> Self {
        self.retry = Retry {
            attempts,
            max_delay,
        };
        self
    }

    #[cfg(any(feature = "rest-core", feature = "scim"))]
    /// Build a REST and SCIM client with an API token.
    ///
    /// # Errors
    /// Returns [Error::InvalidToken] for invalid credentials or a transport
    /// error if client setup fails.
    ///
    /// ```
    /// use pagerduty_sdk::{ClientConfig, Endpoint};
    /// # fn example(token: &str) -> Result<(), pagerduty_sdk::Error> {
    /// let client = ClientConfig::default()
    ///     .token(token, Endpoint::custom("https://api.example.org")?)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn token(&self, token: &str, endpoint: Endpoint) -> Result<Client, Error> {
        Client::build("Token token=", token, endpoint, self)
    }

    #[cfg(any(feature = "rest-core", feature = "scim"))]
    /// Build a REST and SCIM client with an OAuth bearer token.
    ///
    /// # Errors
    /// Returns [Error::InvalidToken] for invalid credentials or a transport
    /// error if client setup fails.
    ///
    /// ```
    /// use pagerduty_sdk::{ClientConfig, Endpoint};
    /// # fn example(token: &str) -> Result<(), pagerduty_sdk::Error> {
    /// let client = ClientConfig::default()
    ///     .bearer(token, Endpoint::custom("https://api.example.org")?)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn bearer(&self, token: &str, endpoint: Endpoint) -> Result<Client, Error> {
        Client::build("Bearer ", token, endpoint, self)
    }

    #[cfg(feature = "events")]
    /// Build a separate Events client with a routing key.
    pub fn events(&self, key: &str, region: Region) -> Result<EventsClient, Error> {
        EventsClient::build(key, region, self)
    }
}

#[cfg(all(test, any(feature = "rest-core", feature = "scim")))]
#[test]
fn invalid_origins_fail_closed() {
    for origin in [
        "",
        "example.org",
        "http://example.org",
        "ftp://example.org",
        "https://",
        "https:///example.org",
        "https://example.org:",
        "https://example.org:65536",
        "https://user:password@example.org",
        "https://user@example.org",
        "https://@example.org",
        "https://example.org/api",
        "https://example.org//",
        "https://example.org/a/..",
        "https://example.org/%2e",
        "https://example.org?",
        "https://example.org/?query",
        "https://example.org#",
        "https://example.org/#fragment",
        "https://example.org\\",
        "https://exam\nple.org",
        "https://example.org ",
    ] {
        assert!(matches!(
            Endpoint::custom(origin),
            Err(Error::InvalidConfig)
        ));
    }
}
