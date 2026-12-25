use std::marker::PhantomData;

#[cfg(feature = "users")]
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{Client, Error};

#[cfg(feature = "users")]
/// A PagerDuty user. List responses can omit some profile fields.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[non_exhaustive]
pub struct User {
    /// Stable PagerDuty ID used for lookup and deletion.
    pub id: String,
    /// Display name.
    pub name: Option<String>,
    /// Account email address, when visible.
    pub email: Option<String>,
    /// Account role as returned by the API.
    pub role: Option<String>,
    /// Other fields, including team references when returned.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[cfg(any(
    feature = "services",
    feature = "teams",
    feature = "escalation-policies"
))]
macro_rules! inventory {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Debug, Deserialize, Serialize)]
        #[non_exhaustive]
        pub struct $name {
            /// Stable PagerDuty ID.
            pub id: String,
            /// Display name.
            pub name: String,
            /// Other fields from the API.
            #[serde(flatten)]
            pub extra: Map<String, Value>,
        }
    };
}

#[cfg(feature = "teams")]
inventory!(Team, "A PagerDuty team.");
#[cfg(feature = "services")]
inventory!(Service, "A PagerDuty service.");
#[cfg(feature = "escalation-policies")]
inventory!(EscalationPolicy, "A PagerDuty escalation policy.");

/// One offset-based page. A missing next offset marks the end of the list.
#[derive(Debug)]
pub struct Page<T> {
    /// Records in API order.
    pub items: Vec<T>,
    /// Offset to pass to the next page request.
    pub next_offset: Option<u32>,
}

/// A typed endpoint borrowed from a client.
pub struct Collection<'a, T> {
    client: &'a Client,
    path: &'static str,
    marker: PhantomData<T>,
}

impl<'a, T: DeserializeOwned> Collection<'a, T> {
    pub(crate) fn new(client: &'a Client, path: &'static str) -> Self {
        Self {
            client,
            path,
            marker: PhantomData,
        }
    }

    /// Collect every page in API order. Use [Self::page] for bounded memory.
    pub async fn list(&self) -> Result<Vec<T>, Error> {
        self.collect(None).await
    }

    /// Fetch one page using an offset starting at zero and a limit of 1 to 100.
    pub async fn page(&self, offset: u32, limit: u32) -> Result<Page<T>, Error> {
        self.fetch(offset, limit, None).await
    }

    async fn collect(&self, query: Option<&str>) -> Result<Vec<T>, Error> {
        let mut results = Vec::new();
        let mut next = Some(0);
        while let Some(offset) = next {
            let page = self.fetch(offset, 100, query).await?;
            results.extend(page.items);
            next = page.next_offset;
        }
        Ok(results)
    }

    async fn fetch(&self, offset: u32, limit: u32, query: Option<&str>) -> Result<Page<T>, Error> {
        if !(1..=100).contains(&limit) {
            return Err(Error::InvalidLimit);
        }
        let mut params = vec![("offset", offset.to_string()), ("limit", limit.to_string())];
        if let Some(q) = query {
            params.push(("query", q.into()));
        }
        let mut body = self.client.get(self.path, &params).await?;
        if body["offset"].as_u64() != Some(offset.into()) {
            return Err(Error::InvalidResponse("unexpected page offset"));
        }
        let items: Vec<T> = serde_json::from_value(body[self.path].take())
            .map_err(|_| Error::InvalidResponse("invalid collection"))?;
        let more = body["more"]
            .as_bool()
            .ok_or(Error::InvalidResponse("missing more flag"))?;
        let next_offset = if more {
            let step = body["limit"]
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .filter(|n| *n > 0 && *n <= limit)
                .ok_or(Error::InvalidResponse("invalid page limit"))?;
            Some(
                offset
                    .checked_add(step)
                    .ok_or(Error::InvalidResponse("offset overflow"))?,
            )
        } else {
            None
        };
        Ok(Page { items, next_offset })
    }
}

#[cfg(feature = "users")]
use crate::client::user_path;
#[cfg(feature = "users")]
impl Collection<'_, User> {
    /// Search by name or email. Results can be partial matches.
    pub async fn search(&self, query: &str) -> Result<Vec<User>, Error> {
        self.collect(Some(query)).await
    }

    /// Retrieve a user by PagerDuty ID.
    pub async fn get(&self, id: &str) -> Result<User, Error> {
        let mut body = self.client.get(&user_path(self.path, id)?, &[]).await?;
        let user: User = serde_json::from_value(body["user"].take())
            .map_err(|_| Error::InvalidResponse("invalid user"))?;
        if user.id != id {
            return Err(Error::InvalidResponse("unexpected user ID"));
        }
        Ok(user)
    }

    /// Delete one user by ID. The client sends one DELETE request without retries.
    ///
    /// If the transport fails, check the user's state before retrying.
    pub async fn delete(&self, id: &str) -> Result<(), Error> {
        self.client
            .request(
                Method::DELETE,
                &user_path(self.path, id)?,
                &[],
                StatusCode::NO_CONTENT,
            )
            .await?;
        Ok(())
    }
}
