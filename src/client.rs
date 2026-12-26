#[cfg(any(feature = "rest-core", feature = "scim"))]
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue};
#[cfg(any(feature = "rest-core", feature = "scim"))]
use std::env;
use std::time::Duration;

use reqwest::{
    Method, Response, StatusCode,
    header::{HeaderMap, RETRY_AFTER},
};
use serde_json::Value;

#[cfg(any(
    feature = "users",
    feature = "teams",
    feature = "services",
    feature = "escalation-policies"
))]
use crate::Collection;
#[cfg(feature = "escalation-policies")]
use crate::EscalationPolicy;
#[cfg(feature = "services")]
use crate::Service;
#[cfg(feature = "teams")]
use crate::Team;
#[cfg(feature = "users")]
use crate::User;
use crate::{ClientConfig, Error, config::Retry};

/// PagerDuty account hosting region.
#[derive(Clone, Copy, Debug, Default)]
pub enum Region {
    /// api.pagerduty.com
    #[default]
    Us,
    /// api.eu.pagerduty.com
    Eu,
}

#[cfg(any(feature = "rest-core", feature = "scim"))]
/// A reusable HTTP client. Clones share the underlying connection pool.
#[derive(Clone)]
pub struct Client {
    pub(crate) retry: Retry,
    pub(crate) http: reqwest::Client,
    pub(crate) origin: String,
}

#[cfg(any(feature = "rest-core", feature = "scim"))]
impl Client {
    /// Use an API key with the US REST API.
    pub fn new(token: &str) -> Result<Self, Error> {
        Self::with_region(token, Region::Us)
    }

    /// Read a US API key from `PAGERDUTY_API_TOKEN`.
    pub fn from_env() -> Result<Self, Error> {
        Self::new(&env::var("PAGERDUTY_API_TOKEN").map_err(|_| Error::InvalidToken)?)
    }

    /// Authenticate with a REST API key in the specified region.
    pub fn with_region(token: &str, region: Region) -> Result<Self, Error> {
        ClientConfig::default().token(token, region)
    }

    /// Authenticate with an OAuth access token in the specified region.
    pub fn with_bearer(token: &str, region: Region) -> Result<Self, Error> {
        ClientConfig::default().bearer(token, region)
    }

    pub(crate) fn build(
        prefix: &str,
        token: &str,
        region: Region,
        config: &ClientConfig,
    ) -> Result<Self, Error> {
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::InvalidToken);
        }
        let mut auth =
            HeaderValue::from_str(&format!("{prefix}{token}")).map_err(|_| Error::InvalidToken)?;
        auth.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, auth);
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        let http = http_client(headers, config)?;
        let origin = match region {
            Region::Us => "https://api.pagerduty.com",
            Region::Eu => "https://api.eu.pagerduty.com",
        };
        Ok(Self {
            retry: config.retry,
            http,
            origin: origin.into(),
        })
    }

    #[cfg(all(test, feature = "full"))]
    pub(crate) fn local(mut self, addr: std::net::SocketAddr) -> Self {
        assert!(addr.ip().is_loopback());
        self.origin = format!("http://{addr}");
        self
    }

    /// User inventory, lookup and deletion.
    #[cfg(feature = "users")]
    pub fn users(&self) -> Collection<'_, User> {
        Collection::new(self, "users")
    }

    /// Team inventory.
    #[cfg(feature = "teams")]
    pub fn teams(&self) -> Collection<'_, Team> {
        Collection::new(self, "teams")
    }

    /// Service inventory.
    #[cfg(feature = "services")]
    pub fn services(&self) -> Collection<'_, Service> {
        Collection::new(self, "services")
    }

    /// Escalation policy inventory.
    #[cfg(feature = "escalation-policies")]
    pub fn escalation_policies(&self) -> Collection<'_, EscalationPolicy> {
        Collection::new(self, "escalation_policies")
    }

    #[cfg(any(
        feature = "scim",
        any(
            feature = "users",
            feature = "teams",
            feature = "services",
            feature = "escalation-policies"
        )
    ))]
    pub(crate) async fn request(
        &self,
        method: Method,
        path: &str,
        params: &[(&str, String)],
        expected: StatusCode,
    ) -> Result<Response, Error> {
        use reqwest::header::ACCEPT;

        let mut request = self.http.request(method, format!("{}/{path}", self.origin));
        let scim = path.starts_with("scim/");
        if scim {
            request = request
                .header(ACCEPT, "application/scim+json")
                .header(CONTENT_TYPE, "application/scim+json");
        } else {
            // The handwritten REST inventory helpers all use the standard REST header.
            #[cfg(feature = "rest-core")]
            {
                request = request.header(ACCEPT, crate::rest::REST_ACCEPT);
            }
        }
        if !params.is_empty() {
            request = request.query(params);
        }
        execute(request, Some(expected), scim, self.retry).await
    }

    #[cfg(any(
        feature = "scim",
        any(
            feature = "users",
            feature = "teams",
            feature = "services",
            feature = "escalation-policies"
        )
    ))]
    pub(crate) async fn get(&self, path: &str, params: &[(&str, String)]) -> Result<Value, Error> {
        self.request(Method::GET, path, params, StatusCode::OK)
            .await?
            .json()
            .await
            .map_err(|err| {
                if err.is_decode() {
                    Error::InvalidResponse("expected a JSON response")
                } else {
                    Error::transport(err)
                }
            })
    }
}

pub(crate) fn http_client(
    headers: HeaderMap,
    config: &ClientConfig,
) -> Result<reqwest::Client, Error> {
    let builder = reqwest::Client::builder()
        .user_agent(config.agent.clone())
        .default_headers(headers)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(config.timeout);
    #[cfg(test)]
    let builder = builder.no_proxy();
    builder.build().map_err(Error::transport)
}

pub(crate) async fn execute(
    request: reqwest::RequestBuilder,
    expected: Option<StatusCode>,
    scim: bool,
    retry: Retry,
) -> Result<Response, Error> {
    let (http, request) = request.build_split();
    let mut request = request.map_err(Error::transport)?;
    let mut attempt = 0;
    let response = loop {
        let next = (attempt < retry.attempts && request.method() == Method::GET)
            .then(|| request.try_clone())
            .flatten();
        let response = http.execute(request).await.map_err(Error::transport)?;
        #[cfg(feature = "tracing")]
        tracing::debug!(
            status = response.status().as_u16(),
            attempt,
            scim,
            "PagerDuty response"
        );
        let Some(next) = next else { break response };
        if !matches!(response.status().as_u16(), 429 | 503) {
            break response;
        }
        let delay = match retry_delay(response.headers()) {
            Some(delay) => delay,
            None if response.headers().contains_key(RETRY_AFTER) => break response,
            None => Duration::from_secs(1 << attempt.min(6)),
        };
        if delay > retry.max_delay {
            break response;
        }
        drop(response);
        tokio::time::sleep(delay).await;
        request = next;
        attempt += 1;
    };
    let status = response.status();
    if status.is_success() && expected.is_none_or(|code| status == code) {
        return Ok(response);
    }
    if status.is_success() {
        return Err(Error::InvalidResponse("unexpected success status"));
    }
    let retry_after = retry_delay(response.headers());
    if scim {
        return Err(Error::ScimApi {
            status: status.as_u16(),
            retry_after,
        });
    }
    let code = response
        .json::<Value>()
        .await
        .ok()
        .and_then(|value| value["error"]["code"].as_u64());
    Err(Error::Api {
        status: status.as_u16(),
        code,
        retry_after,
    })
}

fn retry_delay(headers: &HeaderMap) -> Option<Duration> {
    let mut values = headers.get_all(RETRY_AFTER).iter();
    let value = values.next()?.to_str().ok()?;
    if values.next().is_some() {
        return None;
    }
    if value.bytes().all(|b| b.is_ascii_digit()) {
        return value.parse().ok().map(Duration::from_secs);
    }
    Some(
        httpdate::parse_http_date(value)
            .ok()?
            .duration_since(std::time::SystemTime::now())
            .unwrap_or_default(),
    )
}
#[cfg(any(feature = "scim", feature = "users"))]
pub(crate) fn user_path(collection: &str, id: &str) -> Result<String, Error> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(Error::InvalidId);
    }
    Ok(format!("{collection}/{id}"))
}
