//! PagerDuty REST, SCIM, Events v2 and Webhooks v3 SDK.
//!
//! Reuse a client across requests. Collection helpers follow pagination. Deleting a
//! user requires an explicit call with a single ID.
//!
//! ```no_run
//! # #[cfg(feature="users")]
//! # mod example {
//! use pagerduty_sdk::{Client, Error};
//!
//! # async fn inventory() -> Result<(), Error> {
//! let client = Client::from_env()?;
//! let users = client.users().list().await?;
//! println!("{} users", users.len());
//! # Ok(())
//! # }
//! # }
//! ```

#[cfg(any(feature = "events", feature = "scim", feature = "rest-core"))]
mod client;
#[cfg(any(feature = "events", feature = "scim", feature = "rest-core"))]
mod config;
#[cfg(any(feature = "events", feature = "scim", feature = "rest-core"))]
mod error;
#[cfg(feature = "events")]
mod events;
#[cfg(feature = "rest-core")]
pub mod models;
#[cfg(any(
    feature = "users",
    feature = "teams",
    feature = "services",
    feature = "escalation-policies"
))]
mod resources;
#[cfg(feature = "rest-core")]
mod rest;
#[cfg(feature = "scim")]
mod scim;
#[cfg(feature = "rest-core")]
mod typed;
#[cfg(feature = "webhook-receiver")]
pub mod webhooks;

#[cfg(any(feature = "rest-core", feature = "scim"))]
pub use client::Client;
#[cfg(any(feature = "events", feature = "scim", feature = "rest-core"))]
pub use client::Region;
#[cfg(any(feature = "events", feature = "scim", feature = "rest-core"))]
pub use config::ClientConfig;
#[cfg(any(feature = "events", feature = "scim", feature = "rest-core"))]
pub use error::{ApiFailure, Error, FailureKind};
#[cfg(feature = "events")]
pub use events::{Alert, Change, EventImage, EventLink, EventResponse, EventsClient, Severity};
#[cfg(feature = "services")]
pub use models::CreateServiceBody;
#[cfg(feature = "incidents")]
pub use models::{CreateIncidentBody, Incident, IncidentStatus};
#[cfg(feature = "schedules")]
pub use models::{CreateScheduleBody, Schedule};
#[cfg(feature = "escalation-policies")]
pub use resources::EscalationPolicy;
#[cfg(feature = "services")]
pub use resources::Service;
#[cfg(feature = "teams")]
pub use resources::Team;
#[cfg(feature = "users")]
pub use resources::User;
#[cfg(any(
    feature = "users",
    feature = "teams",
    feature = "services",
    feature = "escalation-policies"
))]
pub use resources::{Collection, Page};
#[cfg(feature = "rest-core")]
pub use rest::{Rest, RestRequest};
#[cfg(feature = "scim")]
pub use scim::{Scim, ScimPage, ScimPatch, ScimProfile, ScimUser, ScimUsers};
#[cfg(feature = "incidents")]
pub use typed::{IncidentList, Incidents};
#[cfg(feature = "rest-core")]
pub use typed::{TypedRequest, TypedRest};
#[cfg(feature = "webhook-receiver")]
pub use webhooks::{Webhook, WebhookError, WebhookEvent, WebhookVerifier};

/// The version of this SDK, as declared in its Cargo manifest.
///
/// ```
/// use pagerduty_sdk::SDK_VERSION;
///
/// println!("SDK version: {SDK_VERSION}");
/// # assert_eq!(SDK_VERSION, env!("CARGO_PKG_VERSION"));
/// ```
pub const SDK_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(all(test, feature = "full"))]
mod tests;
