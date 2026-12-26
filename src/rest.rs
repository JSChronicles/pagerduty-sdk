use reqwest::{
    Method, RequestBuilder, Url,
    header::{ACCEPT, CONTENT_TYPE},
};
use serde::Serialize;
use serde_json::Value;

use crate::{Client, Error};

/// All REST operations from PagerDuty's OpenAPI schema.
/// Methods construct requests. Call [RestRequest::send] to perform I/O.
pub struct Rest<'a>(&'a Client);

impl Client {
    /// Access the complete REST API with the client's existing credentials.
    pub fn rest(&self) -> Rest<'_> {
        Rest(self)
    }
}

/// A single REST operation. Dropping the builder sends nothing.
#[must_use = "call .send().await to perform the request"]
pub struct RestRequest(Result<RequestBuilder, Error>, crate::config::Retry);

impl RestRequest {
    fn new(
        client: &Client,
        method: Method,
        path: &str,
        args: &[&str],
        accept: Option<&'static str>,
    ) -> Self {
        let Ok(mut url) = Url::parse(&client.origin) else {
            return Self(
                Err(Error::InvalidResponse("invalid API origin")),
                client.retry,
            );
        };
        let mut args = args.iter();
        {
            let Ok(mut segments) = url.path_segments_mut() else {
                return Self(
                    Err(Error::InvalidResponse("invalid API origin")),
                    client.retry,
                );
            };
            for segment in path[1..].split('/') {
                if segment.starts_with('{') {
                    let Some(&arg) = args.next() else {
                        return Self(Err(Error::InvalidId), client.retry);
                    };
                    if matches!(arg, "" | "." | "..") || arg.chars().any(char::is_control) {
                        return Self(Err(Error::InvalidId), client.retry);
                    }
                    segments.push(arg);
                } else {
                    segments.push(segment);
                }
            }
        }
        let mut request = client.http.request(method, url);
        if let Some(value) = accept {
            request = request.header(ACCEPT, value);
        }
        Self(Ok(request), client.retry)
    }

    /// Append query parameters. Use pairs to repeat keys such as `statuses[]`.
    pub fn query<T: Serialize + ?Sized>(self, params: &T) -> Self {
        Self(self.0.map(|request| request.query(params)), self.1)
    }

    /// Supply the acting user's email for operations requiring a From header.
    pub fn from_email(self, email: &str) -> Self {
        Self(self.0.map(|request| request.header("From", email)), self.1)
    }

    /// Serialize the full request body, including any endpoint-specific wrapper.
    pub fn json<T: Serialize + ?Sized>(self, body: &T) -> Self {
        Self(self.0.map(|request| request.json(body)), self.1)
    }

    /// Upload enrichment records in text/csv format.
    pub fn csv(self, content: impl Into<Vec<u8>>) -> Self {
        Self(
            self.0.map(|request| {
                request
                    .header(CONTENT_TYPE, "text/csv")
                    .body(content.into())
            }),
            self.1,
        )
    }

    /// Send once. Returns the complete JSON response or null for an empty body.
    /// Non-success statuses return [Error::Api].
    pub async fn send(self) -> Result<Value, Error> {
        let response = crate::client::execute(self.0?, None, false, self.1).await?;
        let bytes = response.bytes().await.map_err(Error::transport)?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&bytes)
            .map_err(|_| Error::InvalidResponse("expected a JSON response"))
    }
}

macro_rules! operations {
    ($($gate:literal $name:ident($($arg:ident),*) $method:ident $path:literal, $accept:expr, $doc:literal;)*) => {
        impl Rest<'_> {
            $(
                #[cfg(feature=$gate)]
                #[doc = concat!("`", stringify!($method), " ", $path, "` ", $doc)]
                pub fn $name(&self, $($arg: &str),*) -> RestRequest {
                    RestRequest::new(self.0, Method::$method, $path, &[$($arg),*], $accept)
                }
            )*
        }

        #[cfg(test)]
        #[test]
        fn all_routes_build() {
            let client = Client::new("fixture").unwrap();
            let rest = client.rest();
            let mut count = 0;
            $(
                #[cfg(feature=$gate)] {
                    check_route(rest.$name($(stringify!($arg)),*), stringify!($method), $path, $accept);
                    count += 1;
                }
            )*
            assert_eq!(count, 0 $(+ usize::from(cfg!(feature=$gate)))*);
            #[cfg(feature="rest")]
            assert_eq!(count, 477);
        }
    }
}

include!("operations.rs");

#[cfg(all(test, feature = "users"))]
#[test]
fn regional_request_urls() {
    use crate::{ClientConfig, Endpoint};
    let config = ClientConfig::default();
    for (client, origin) in [
        (
            config.token("fixture", Endpoint::Us),
            "https://api.pagerduty.com",
        ),
        (
            config.bearer("fixture", Endpoint::Eu),
            "https://api.eu.pagerduty.com",
        ),
        (
            config.token(
                "fixture",
                Endpoint::custom("https://API.example.org:8443/").unwrap(),
            ),
            "https://api.example.org:8443",
        ),
        (
            config.bearer("fixture", Endpoint::custom("https://[::1]:8443").unwrap()),
            "https://[::1]:8443",
        ),
    ] {
        let client = client.unwrap();
        let rest = client.rest();
        let check = |request: RestRequest, path: &str| {
            let request = request.0.unwrap().build().unwrap();
            assert_eq!(request.url().as_str(), format!("{origin}{path}"));
        };
        check(
            rest.get_user("a/b?#").query(&[("query", "a+b &")]),
            "/users/a%2Fb%3F%23?query=a%2Bb+%26",
        );
        #[cfg(feature = "teams")]
        check(rest.list_teams(), "/teams");
        #[cfg(feature = "services")]
        check(rest.list_services(), "/services");
        #[cfg(feature = "escalation-policies")]
        check(rest.list_escalation_policies(), "/escalation_policies");
    }
}

#[cfg(test)]
fn check_route(request: RestRequest, verb: &str, template: &str, accept: Option<&str>) {
    let request = request.0.unwrap().build().unwrap();
    let path = template
        .replace("{type}", "session_type")
        .replace(['{', '}'], "");
    assert_eq!(request.method(), verb);
    assert_eq!(request.url().path(), path);
    assert_eq!(
        request.headers().get(ACCEPT).map(|v| v.to_str().unwrap()),
        accept,
        "{verb} {path}"
    );
}

impl RestRequest {
    /// Collect a named array from a GET endpoint. Reuses the original filters,
    /// replaces paging keys and rejects repeated cursors or non-advancing offsets.
    pub async fn all<T: serde::de::DeserializeOwned>(self, field: &str) -> Result<Vec<T>, Error> {
        let (client, request) = self.0?.build_split();
        let mut request = request.map_err(Error::transport)?;
        if field.is_empty() || request.method() != Method::GET {
            return Err(Error::InvalidCollection);
        }
        let mut seen = std::collections::HashSet::new();
        let mut results = Vec::new();
        let mut offset = 0;
        for (key, value) in request.url().query_pairs() {
            match key.as_ref() {
                "offset" => offset = value.parse::<u64>().map_err(|_| Error::InvalidCollection)?,
                "cursor" => {
                    seen.insert(value.into_owned());
                }
                _ => {}
            }
        }
        loop {
            let copy = request.try_clone().ok_or(Error::InvalidCollection)?;
            let page = Self(Ok(RequestBuilder::from_parts(client.clone(), copy)), self.1);
            let mut body = page.send().await?;
            let items = body
                .get_mut(field)
                .ok_or(Error::InvalidResponse("missing collection"))?
                .take();
            let records: Vec<T> = serde_json::from_value(items)
                .map_err(|_| Error::InvalidResponse("invalid REST collection"))?;
            let empty = records.is_empty();
            results.extend(records);
            let (key, value) =
                if let Some(cursor) = body.get("next_cursor").filter(|c| !c.is_null()) {
                    let cursor = cursor
                        .as_str()
                        .ok_or(Error::InvalidResponse("invalid cursor"))?;
                    if cursor.is_empty() {
                        break;
                    }
                    if !seen.insert(cursor.to_owned()) {
                        return Err(Error::InvalidResponse("repeated cursor"));
                    }
                    ("cursor", cursor.to_owned())
                } else if body
                    .get("more")
                    .map(Value::as_bool)
                    .unwrap_or(Some(false))
                    .ok_or(Error::InvalidResponse("invalid more flag"))?
                {
                    if body["offset"].as_u64() != Some(offset) || empty {
                        return Err(Error::InvalidResponse("unexpected offset or empty page"));
                    }
                    let step = body["limit"]
                        .as_u64()
                        .filter(|n| *n > 0)
                        .ok_or(Error::InvalidResponse("invalid page limit"))?;
                    offset = offset
                        .checked_add(step)
                        .ok_or(Error::InvalidResponse("offset overflow"))?;
                    ("offset", offset.to_string())
                } else {
                    break;
                };
            let url = request.url_mut();
            let filters: Vec<_> = url
                .query_pairs()
                .filter(|(k, _)| k != key)
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect();
            url.query_pairs_mut()
                .clear()
                .extend_pairs(filters)
                .append_pair(key, &value);
        }
        Ok(results)
    }
}
