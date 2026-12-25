//! Unofficial async client for the PagerDuty REST, SCIM and Events v2 APIs.
//!
//! Reuse a client across requests. Collection helpers follow pagination. Deleting a
//! user requires an explicit call with a single ID.
//!
//! ```no_run
//! use pagerduty_sdk::{Client, Error};
//!
//! # async fn inventory() -> Result<(), Error> {
//! let client = Client::from_env()?;
//! let users = client.users().list().await?;
//! println!("{} users", users.len());
//! # Ok(())
//! # }
//! ```

mod client;
mod config;
mod error;
mod events;
pub mod models;
mod resources;
mod rest;
mod scim;
mod typed;

pub use client::{Client, Region};
pub use config::ClientConfig;
pub use error::{ApiFailure, Error, FailureKind};
pub use events::{Alert, Change, EventImage, EventLink, EventResponse, EventsClient, Severity};
pub use models::{
    CreateIncidentBody, CreateScheduleBody, CreateServiceBody, Incident, IncidentStatus, Schedule,
};
pub use resources::{Collection, EscalationPolicy, Page, Service, Team, User};
pub use rest::{Rest, RestRequest};
pub use scim::{Scim, ScimPage, ScimPatch, ScimProfile, ScimUser, ScimUsers};
pub use typed::{IncidentList, Incidents, TypedRequest, TypedRest};

/// The version of this SDK, as declared in its Cargo manifest.
///
/// ```
/// use pagerduty_sdk::SDK_VERSION;
///
/// println!("SDK version: {SDK_VERSION}");
/// # assert_eq!(SDK_VERSION, env!("CARGO_PKG_VERSION"));
/// ```
pub const SDK_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests;
