use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{Client, Error, client::user_path};

const USERS: &str = "scim/v2/Users";

/// PagerDuty SCIM 2.0 endpoints.
pub struct Scim<'a>(&'a Client);

/// User operations in the SCIM directory.
pub struct ScimUsers<'a>(&'a Client);

impl Client {
    /// Access SCIM with this client's region and credentials.
    pub fn scim(&self) -> Scim<'_> {
        Scim(self)
    }
}

impl<'a> Scim<'a> {
    /// List, look up or delete SCIM users.
    pub fn users(&self) -> ScimUsers<'a> {
        ScimUsers(self.0)
    }
}

/// A SCIM directory entry.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ScimUser {
    /// SCIM resource ID for lookup and deletion.
    pub id: String,
    /// Login name.
    pub user_name: Option<String>,
    /// Human-readable name.
    pub display_name: Option<String>,
    /// Identifier assigned by the provisioning system.
    pub external_id: Option<String>,
    /// Whether the account is active.
    pub active: Option<bool>,
    /// Additional attributes, including roles and entitlements.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A page of SCIM directory entries.
#[derive(Debug)]
#[non_exhaustive]
pub struct ScimPage {
    /// Users in API order.
    pub items: Vec<ScimUser>,
    /// Number of matching users across all pages.
    pub total_results: u32,
    /// One-based start index for the next request, if any.
    pub next_start_index: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListResponse {
    start_index: u32,
    total_results: u32,
    items_per_page: Option<u32>,
    #[serde(rename = "Resources", default)]
    resources: Vec<ScimUser>,
}

impl ScimUsers<'_> {
    /// Collect all users in API order.
    pub async fn list(&self) -> Result<Vec<ScimUser>, Error> {
        self.collect(None).await
    }

    /// Collect matches for a SCIM expression such as `userName eq "a@example.org"`.
    /// PagerDuty supports userName and externalId. Pass the expression without URL encoding.
    pub async fn filter(&self, expression: &str) -> Result<Vec<ScimUser>, Error> {
        self.collect(Some(expression)).await
    }

    async fn collect(&self, filter: Option<&str>) -> Result<Vec<ScimUser>, Error> {
        let mut users = Vec::new();
        let mut next = Some(1);
        while let Some(start) = next {
            let page = self.fetch(start, 100, filter).await?;
            users.extend(page.items);
            next = page.next_start_index;
        }
        Ok(users)
    }

    /// Fetch one page starting at index 1 or higher, with a count of 1 to 100.
    pub async fn page(&self, start_index: u32, count: u32) -> Result<ScimPage, Error> {
        self.fetch(start_index, count, None).await
    }

    async fn fetch(
        &self,
        start_index: u32,
        count: u32,
        filter: Option<&str>,
    ) -> Result<ScimPage, Error> {
        if start_index == 0 {
            return Err(Error::InvalidStartIndex);
        }
        if !(1..=100).contains(&count) {
            return Err(Error::InvalidLimit);
        }
        let mut params = vec![
            ("startIndex", start_index.to_string()),
            ("count", count.to_string()),
        ];
        if let Some(expression) = filter {
            params.push(("filter", expression.into()));
        }
        let body = self.0.get(USERS, &params).await?;
        let page: ListResponse = serde_json::from_value(body)
            .map_err(|_| Error::InvalidResponse("invalid SCIM list"))?;
        if page.start_index != start_index || page.resources.len() > count as usize {
            return Err(Error::InvalidResponse("unexpected SCIM page"));
        }
        let returned = page.resources.len() as u32;
        let remaining = page.total_results.saturating_sub(start_index - 1);
        if page.items_per_page.is_some_and(|n| n != returned)
            || returned > remaining
            || (returned == 0 && remaining > 0)
        {
            return Err(Error::InvalidResponse("inconsistent SCIM page size"));
        }
        Ok(ScimPage {
            items: page.resources,
            total_results: page.total_results,
            next_start_index: (returned < remaining).then(|| start_index + returned),
        })
    }

    /// Retrieve a user by SCIM resource ID.
    pub async fn get(&self, id: &str) -> Result<ScimUser, Error> {
        let body = self.0.get(&user_path(USERS, id)?, &[]).await?;
        let user: ScimUser = serde_json::from_value(body)
            .map_err(|_| Error::InvalidResponse("invalid SCIM user"))?;
        if user.id != id {
            return Err(Error::InvalidResponse("unexpected SCIM user ID"));
        }
        Ok(user)
    }

    /// Delete one user by SCIM resource ID without retries. Only HTTP 204 confirms deletion.
    /// Check the user's state after a transport failure before retrying.
    pub async fn delete(&self, id: &str) -> Result<(), Error> {
        self.0
            .request(
                Method::DELETE,
                &user_path(USERS, id)?,
                &[],
                StatusCode::NO_CONTENT,
            )
            .await?;
        Ok(())
    }
}

/// Writable attributes used by SCIM POST and PUT.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ScimProfile {
    pub user_name: String,
    pub display_name: String,
    /// Additional writable fields. Setting active to false on update deletes the user.
    #[serde(flatten)]
    pub attributes: Map<String, Value>,
}

impl ScimProfile {
    /// Required attributes for a new or replacement user.
    pub fn new(user_name: &str, display_name: &str) -> Self {
        Self {
            user_name: user_name.into(),
            display_name: display_name.into(),
            attributes: Map::new(),
        }
    }

    /// Set the user's primary role.
    pub fn role(mut self, role: &str) -> Self {
        self.attributes.insert(
            "roles".into(),
            serde_json::json!([{"value":role,"primary":true}]),
        );
        self
    }

    /// Assign a license entitlement.
    pub fn license(mut self, id: &str) -> Self {
        self.attributes.insert(
            "entitlements".into(),
            serde_json::json!([{"value":id,"type":"license"}]),
        );
        self
    }
}

/// One SCIM patch instruction. An absent path applies a value to the resource.
#[derive(Clone, Serialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum ScimPatch {
    Add {
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        value: Value,
    },
    Replace {
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        value: Value,
    },
    Remove {
        path: String,
    },
}

impl Scim<'_> {
    /// Discover supported SCIM features and authentication schemes.
    pub async fn service_provider_config(&self) -> Result<Value, Error> {
        self.0.get("scim/v2/ServiceProviderConfig", &[]).await
    }
    /// Discover supported resource types.
    pub async fn resource_types(&self) -> Result<Value, Error> {
        self.0.get("scim/v2/ResourceTypes", &[]).await
    }
    /// Retrieve the schema discovery document.
    pub async fn schemas(&self) -> Result<Value, Error> {
        self.0.get("scim/v2/Schemas", &[]).await
    }
    /// Retrieve one schema by URN.
    pub async fn schema(&self, id: &str) -> Result<Value, Error> {
        if matches!(id, "" | "." | "..")
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b":.-_".contains(&b))
        {
            return Err(Error::InvalidId);
        }
        self.0.get(&format!("scim/v2/Schemas/{id}"), &[]).await
    }
}

impl ScimUsers<'_> {
    /// Provision a user. May allocate a license.
    pub async fn create(&self, profile: &ScimProfile) -> Result<ScimUser, Error> {
        self.write(Method::POST, None, profile)
            .await?
            .ok_or(Error::InvalidResponse("missing created user"))
    }

    /// Replace a user's profile. Setting active to false deletes the user.
    /// A successful 204 returns None.
    pub async fn update(&self, id: &str, profile: &ScimProfile) -> Result<Option<ScimUser>, Error> {
        self.write(Method::PUT, Some(id), profile).await
    }

    /// Apply ordered changes. Setting active to false deletes the user.
    /// A successful 204 returns None.
    pub async fn patch(
        &self,
        id: &str,
        operations: &[ScimPatch],
    ) -> Result<Option<ScimUser>, Error> {
        if operations.is_empty() {
            return Err(Error::EmptyPatch);
        }
        let body = serde_json::json!({
            "schemas":["urn:ietf:params:scim:api:messages:2.0:PatchOp"], "Operations":operations
        });
        self.write(Method::PATCH, Some(id), &body).await
    }

    async fn write<T: Serialize>(
        &self,
        method: Method,
        id: Option<&str>,
        body: &T,
    ) -> Result<Option<ScimUser>, Error> {
        let path = match id {
            Some(id) => user_path(USERS, id)?,
            None => USERS.to_owned(),
        };
        let request = self
            .0
            .http
            .request(method, format!("{}/{path}", self.0.origin))
            .header("accept", "application/scim+json")
            .header("content-type", "application/json")
            .json(body);
        let response = crate::client::execute(request, None, true, self.0.retry).await?;
        match (id, response.status()) {
            (Some(_), StatusCode::NO_CONTENT) => return Ok(None),
            (Some(_), StatusCode::OK) | (None, StatusCode::CREATED) => {}
            _ => return Err(Error::InvalidResponse("unexpected SCIM write status")),
        }
        let user: ScimUser = response.json().await.map_err(|err| {
            if err.is_decode() {
                Error::InvalidResponse("invalid SCIM user")
            } else {
                Error::transport(err)
            }
        })?;
        if user.id.is_empty() || id.is_some_and(|expected| expected != user.id) {
            return Err(Error::InvalidResponse("unexpected SCIM user ID"));
        }
        Ok(Some(user))
    }
}
