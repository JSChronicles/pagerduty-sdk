use reqwest::{StatusCode, header::HeaderMap};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{Error, Region};

/// Events v2 sender. Uses a routing key independently of REST authentication.
#[derive(Clone)]
pub struct EventsClient {
    http: reqwest::Client,
    routing_key: String,
    pub(crate) origin: String,
}

/// Severity of a triggered alert.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Critical impact.
    Critical,
    /// Error condition.
    Error,
    /// Warning condition.
    Warning,
    /// Informational event.
    Info,
}

/// Related resource attached to an event.
#[derive(Clone, Debug, Serialize)]
pub struct EventLink {
    /// Destination URL.
    pub href: String,
    /// Display text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// Image attached to an event.
#[derive(Clone, Debug, Serialize)]
pub struct EventImage {
    /// HTTPS image URL.
    pub src: String,
    /// Optional click destination.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    /// Accessible description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
}

/// Trigger payload and optional correlation, client and attachment fields.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Alert {
    /// Short description.
    pub summary: String,
    /// Affected system.
    pub source: String,
    /// Perceived severity.
    pub severity: Severity,
    /// Correlation key for subsequent actions.
    pub dedup_key: Option<String>,
    /// Reporting application.
    pub client: Option<String>,
    /// Reporting application's URL.
    pub client_url: Option<String>,
    /// RFC 3339 event time.
    pub timestamp: Option<String>,
    /// System component.
    pub component: Option<String>,
    /// Logical grouping.
    pub group: Option<String>,
    /// Event class.
    pub class: Option<String>,
    /// Additional JSON fields.
    pub custom_details: Map<String, Value>,
    /// Related links.
    pub links: Vec<EventLink>,
    /// Related images.
    pub images: Vec<EventImage>,
}

impl Alert {
    /// Construct a trigger with the required payload fields.
    pub fn new(summary: impl Into<String>, source: impl Into<String>, severity: Severity) -> Self {
        Self {
            summary: summary.into(),
            source: source.into(),
            severity,
            dedup_key: None,
            client: None,
            client_url: None,
            timestamp: None,
            component: None,
            group: None,
            class: None,
            custom_details: Map::new(),
            links: vec![],
            images: vec![],
        }
    }
}

/// A deployment or other change event.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct Change {
    /// Short description.
    pub summary: String,
    /// System that changed.
    pub source: Option<String>,
    /// RFC 3339 change time.
    pub timestamp: Option<String>,
    /// Additional JSON fields.
    pub custom_details: Map<String, Value>,
    /// Related links.
    pub links: Vec<EventLink>,
    /// Related images.
    pub images: Vec<EventImage>,
}

impl Change {
    /// Construct a change with a summary.
    pub fn new(summary: impl Into<String>) -> Self {
        Self {
            summary: summary.into(),
            ..Self::default()
        }
    }
}

/// Accepted Events API response.
#[derive(Debug, Deserialize)]
#[non_exhaustive]
pub struct EventResponse {
    /// Processing status.
    pub status: String,
    /// Server message, if provided.
    pub message: Option<String>,
    /// Correlation key returned for an alert.
    pub dedup_key: Option<String>,
}

impl EventsClient {
    /// Use a US integration routing key.
    pub fn new(key: &str) -> Result<Self, Error> {
        Self::with_region(key, Region::Us)
    }

    /// Read a US routing key from PAGERDUTY_ROUTING_KEY.
    pub fn from_env() -> Result<Self, Error> {
        Self::new(&std::env::var("PAGERDUTY_ROUTING_KEY").map_err(|_| Error::InvalidToken)?)
    }

    /// Send events to the integration's region.
    pub fn with_region(key: &str, region: Region) -> Result<Self, Error> {
        crate::ClientConfig::default().events(key, region)
    }
    pub(crate) fn build(
        key: &str,
        region: Region,
        config: &crate::ClientConfig,
    ) -> Result<Self, Error> {
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::InvalidToken);
        }
        let origin = match region {
            Region::Us => "https://events.pagerduty.com",
            Region::Eu => "https://events.eu.pagerduty.com",
        };
        Ok(Self {
            http: crate::client::http_client(HeaderMap::new(), config)?,
            routing_key: key.into(),
            origin: origin.into(),
        })
    }

    /// Trigger an alert. Keep the response dedup key for subsequent actions.
    pub async fn trigger(&self, alert: &Alert) -> Result<EventResponse, Error> {
        if alert.summary.trim().is_empty()
            || alert.source.trim().is_empty()
            || alert
                .dedup_key
                .as_ref()
                .is_some_and(|key| key.trim().is_empty())
        {
            return Err(Error::InvalidEvent);
        }
        let mut body = json!({
            "event_action":"trigger", "dedup_key":alert.dedup_key,
            "client":alert.client, "client_url":alert.client_url,
            "payload": { "summary":alert.summary, "source":alert.source,
                "severity":alert.severity, "timestamp":alert.timestamp,
                "component":alert.component, "group":alert.group, "class":alert.class,
                "custom_details":alert.custom_details },
        });
        attach(&mut body, &alert.links, &alert.images);
        self.send("enqueue", body).await
    }

    /// Acknowledge an existing alert by its dedup key.
    pub async fn acknowledge(&self, key: &str) -> Result<EventResponse, Error> {
        self.action("acknowledge", key).await
    }

    /// Resolve an existing alert by its dedup key.
    pub async fn resolve(&self, key: &str) -> Result<EventResponse, Error> {
        self.action("resolve", key).await
    }

    async fn action(&self, action: &str, key: &str) -> Result<EventResponse, Error> {
        if key.trim().is_empty() {
            return Err(Error::InvalidEvent);
        }
        self.send("enqueue", json!({"event_action":action, "dedup_key":key}))
            .await
    }

    /// Submit a change event.
    pub async fn change(&self, change: &Change) -> Result<EventResponse, Error> {
        if change.summary.trim().is_empty() {
            return Err(Error::InvalidEvent);
        }
        let mut body = json!({"payload":{
            "summary":change.summary, "timestamp":change.timestamp,
            "source":change.source, "custom_details":change.custom_details
        }});
        attach(&mut body, &change.links, &change.images);
        self.send("change/enqueue", body).await
    }

    async fn send(&self, path: &str, mut body: Value) -> Result<EventResponse, Error> {
        body["routing_key"] = Value::String(self.routing_key.clone());
        let request = self
            .http
            .post(format!("{}/v2/{path}", self.origin))
            .json(&body);
        let response = crate::client::execute(
            request,
            Some(StatusCode::ACCEPTED),
            false,
            Default::default(),
        )
        .await?;
        response.json().await.map_err(|err| {
            if err.is_decode() {
                Error::InvalidResponse("invalid Events API response")
            } else {
                Error::transport(err)
            }
        })
    }
}

fn attach(body: &mut Value, links: &[EventLink], images: &[EventImage]) {
    if let Some(object) = body.as_object_mut() {
        object.retain(|_, value| !value.is_null());
    }
    if let Some(payload) = body["payload"].as_object_mut() {
        payload.retain(|_, value| !value.is_null());
    }
    if !links.is_empty() {
        body["links"] = json!(links);
    }
    if !images.is_empty() {
        body["images"] = json!(images);
    }
}
