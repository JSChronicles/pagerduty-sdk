//! Framework-independent PagerDuty Webhooks v3 receiver.
//!
//! Pass the unmodified request body and X-PagerDuty-Signature to
//! [WebhookVerifier::verify_and_parse] before acting on an event.
//! Deduplicate by [Webhook::id] in the application before applying side effects.

use ring::hmac;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::fmt;

/// HTTP header carrying one or more versioned signatures.
pub const SIGNATURE_HEADER: &str = "X-PagerDuty-Signature";

/// Verification and parsing errors omit payloads and signing material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebhookError {
    EmptySecret,
    InvalidSignature,
    InvalidPayload,
}

impl fmt::Display for WebhookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EmptySecret => "missing webhook signing secret",
            Self::InvalidSignature => "missing or invalid webhook signature",
            Self::InvalidPayload => "invalid webhook payload",
        })
    }
}

impl std::error::Error for WebhookError {}

/// Verifies HMAC-SHA256 signatures using a webhook subscription's signing secret.
/// Use one verifier per subscription. The secret is distinct from an API token.
pub struct WebhookVerifier(hmac::Key);

impl WebhookVerifier {
    /// Prepare a signing key for reuse across incoming deliveries.
    pub fn new(secret: impl AsRef<[u8]>) -> Result<Self, WebhookError> {
        let secret = secret.as_ref();
        if secret.is_empty() {
            return Err(WebhookError::EmptySecret);
        }
        Ok(Self(hmac::Key::new(hmac::HMAC_SHA256, secret)))
    }

    /// Accept any valid v1 signature in the comma-separated header during rotation.
    /// This authenticates the body but does not prevent replay.
    pub fn verify(&self, body: &[u8], header: &str) -> Result<(), WebhookError> {
        for part in header.split(',') {
            let Some(hex) = part.trim().strip_prefix("v1=") else {
                continue;
            };
            if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            let mut tag = [0u8; 32];
            for (i, byte) in tag.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)
                    .map_err(|_| WebhookError::InvalidSignature)?;
            }
            if hmac::verify(&self.0, body, &tag).is_ok() {
                return Ok(());
            }
        }
        Err(WebhookError::InvalidSignature)
    }

    /// Verify the raw body first, then decode the envelope and typed event data.
    pub fn verify_and_parse(&self, body: &[u8], header: &str) -> Result<Webhook, WebhookError> {
        self.verify(body, header)?;
        #[cfg(feature = "tracing")]
        tracing::debug!("PagerDuty webhook signature verified");
        Webhook::parse_unverified(body)
    }
}

/// A received delivery. Use the verifier for untrusted input.
#[derive(Clone, Deserialize)]
#[serde(try_from = "Envelope")]
#[non_exhaustive]
pub struct Webhook {
    /// Unique event identifier for deduplication.
    pub id: String,
    pub resource_type: String,
    /// ISO 8601 occurrence timestamp as sent by PagerDuty.
    pub occurred_at: String,
    pub agent: Option<Reference>,
    pub client: Option<EventClient>,
    pub event: WebhookEvent,
    /// Unrecognized metadata from inside the event envelope.
    pub extra: Map<String, Value>,
}

impl Webhook {
    /// Decode a trusted body without checking its signature.
    pub fn parse_unverified(body: &[u8]) -> Result<Self, WebhookError> {
        serde_json::from_slice(body).map_err(|_| WebhookError::InvalidPayload)
    }
}

impl fmt::Debug for Webhook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Webhook").finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct Envelope {
    event: WireEvent,
}

#[derive(Deserialize)]
struct WireEvent {
    id: String,
    event_type: String,
    resource_type: String,
    occurred_at: String,
    agent: Option<Reference>,
    client: Option<EventClient>,
    data: Map<String, Value>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl TryFrom<Envelope> for Webhook {
    type Error = WebhookError;
    fn try_from(envelope: Envelope) -> Result<Self, Self::Error> {
        let raw = envelope.event;
        if [
            &raw.id,
            &raw.event_type,
            &raw.resource_type,
            &raw.occurred_at,
        ]
        .iter()
        .any(|s| s.trim().is_empty())
        {
            return Err(WebhookError::InvalidPayload);
        }
        Ok(Self {
            id: raw.id,
            resource_type: raw.resource_type,
            occurred_at: raw.occurred_at,
            agent: raw.agent,
            client: raw.client,
            extra: raw.extra,
            event: WebhookEvent::decode(raw.event_type, Value::Object(raw.data))?,
        })
    }
}

// Nested attributes can be absent or null, especially on deletion and automated events.
macro_rules! payloads {
    ($($name:ident { $($(#[$attr:meta])* $key:ident : $ty:ty),* $(,)? })*) => {
        $(
            #[derive(Clone, Deserialize)]
            #[non_exhaustive]
            pub struct $name {
                $($(#[$attr])* pub $key: Option<$ty>,)*
                #[serde(flatten)]
                pub extra: Map<String,Value>,
            }
            impl fmt::Debug for $name {
                fn fmt(&self, f:&mut fmt::Formatter<'_>) -> fmt::Result {
                    f.debug_struct(stringify!($name)).finish_non_exhaustive()
                }
            }
        )*
    }
}

payloads! {
    Reference { id:String, #[serde(rename="type")] kind:String, summary:String,
        #[serde(rename="self")] api_url:String, html_url:String }
    EventClient { name:String, url:String }
    IncidentType { name:String }
    ConferenceBridge { conference_number:String, conference_url:String }
    Incident {
        id:String, title:String, number:u64, status:String, incident_key:String,
        #[serde(rename="self")] api_url:String, html_url:String, created_at:String,
        reopened_at:String, incident_type:IncidentType, service:Reference, assignees:Vec<Reference>,
        escalation_policy:Reference, teams:Vec<Reference>, priority:Reference, urgency:String,
        conference_bridge:ConferenceBridge, resolve_reason:Value
    }
    ConferenceNumber { label:String, number:String }
    IncidentConferenceBridge { incident:Reference, conference_numbers:Vec<ConferenceNumber>, conference_url:String }
    CustomField { id:String, name:String, namespace:String, field_type:String, data_type:String,
        #[serde(rename="type")] kind:String, value:Value }
    IncidentFieldValues { incident:Reference, custom_fields:Vec<CustomField>, changed_custom_fields:Vec<CustomField> }
    IncidentNote { incident:Reference, id:String, content:String, trimmed:bool }
    RoleAssignment { id:String, assignee:Reference, old_assignee:Reference, incident:Reference, role:Reference, status:String }
    IncidentRoleAssignment { incident_role_assignments:Vec<RoleAssignment> }
    IncidentStatusUpdate { incident:Reference, id:String, message:String, trimmed:bool }
    IncidentResponder { incident:Reference, user:Reference, escalation_policy:Reference, message:String, state:String }
    IncidentTask { id:String, name:String, description:String, summary:String, status:String,
        assignees:Vec<Reference>, incident:Reference }
    IncidentWorkflowInstance { id:String, summary:String, incident_workflow:Reference,
        workflow_trigger:Reference, incident:Reference, service:Reference }
    IncidentActionInvocation { id:String, #[serde(rename="self")] api_url:String, html_url:String,
        incident:Reference, action:Reference, state:String }
    Service { id:String, name:String, summary:String, #[serde(rename="self")] api_url:String,
        html_url:String, alert_creation:String, teams:Vec<Reference> }
    ServiceFieldValues { service:Reference, custom_fields:Vec<CustomField>, changed_custom_fields:Vec<CustomField> }
    MeetingParticipant { name:String, email:String }
    ScribeSummary { scribe_id:String, incident:Reference, meeting:Reference, meeting_summary:String,
        key_points:String, next_steps:String, is_truncated:bool, meeting_participants:Vec<MeetingParticipant>, error:String }
    Ping { message:String }
}

macro_rules! events {
    ($($variant:ident($payload:ident) => $wire:literal),+ $(,)?) => {
        /// Event-specific payloads dispatched by the wire event_type.
        #[derive(Clone)]
        #[non_exhaustive]
        pub enum WebhookEvent {
            $(#[doc = $wire] $variant(Box<$payload>),)+
            /// Future event types retain their original name and data.
            Unknown { event_type:String, data:Value },
        }

        impl WebhookEvent {
            /// Name used by the subscription API.
            pub fn event_type(&self) -> &str {
                match self {
                    $(Self::$variant(_) => $wire,)+
                    Self::Unknown { event_type,.. } => event_type,
                }
            }

            /// Known wire names, including the test ping.
            pub const TYPES: &'static [&'static str] = &[$($wire,)+];

            fn decode(event_type:String, data:Value)->Result<Self,WebhookError>{
                match event_type.as_str() {
                    $($wire => serde_json::from_value(data).map(Self::$variant)
                        .map_err(|_|WebhookError::InvalidPayload),)+
                    _ => Ok(Self::Unknown {event_type,data}),
                }
            }
        }
    }
}

events! {
    IncidentAcknowledged(Incident) => "incident.acknowledged",
    IncidentAnnotated(IncidentNote) => "incident.annotated",
    IncidentConferenceBridgeUpdated(IncidentConferenceBridge) => "incident.conference_bridge.updated",
    IncidentCustomFieldValuesUpdated(IncidentFieldValues) => "incident.custom_field_values.updated",
    IncidentDelegated(Incident) => "incident.delegated",
    IncidentEscalated(Incident) => "incident.escalated",
    IncidentTypeChanged(Incident) => "incident.incident_type.changed",
    IncidentPriorityUpdated(Incident) => "incident.priority_updated",
    IncidentReassigned(Incident) => "incident.reassigned",
    IncidentReopened(Incident) => "incident.reopened",
    IncidentResolved(Incident) => "incident.resolved",
    IncidentResponderAdded(IncidentResponder) => "incident.responder.added",
    IncidentResponderReplied(IncidentResponder) => "incident.responder.replied",
    IncidentRoleAssigned(IncidentRoleAssignment) => "incident.role.assigned",
    IncidentServiceUpdated(Incident) => "incident.service_updated",
    IncidentStatusUpdatePublished(IncidentStatusUpdate) => "incident.status_update_published",
    IncidentTaskCompleted(IncidentTask) => "incident.task.completed",
    IncidentTaskCreated(IncidentTask) => "incident.task.created",
    IncidentTaskUpdated(IncidentTask) => "incident.task.updated",
    IncidentTriggered(Incident) => "incident.triggered",
    IncidentUnacknowledged(Incident) => "incident.unacknowledged",
    IncidentActionInvocationCreated(IncidentActionInvocation) => "incident.action_invocation.created",
    IncidentActionInvocationTerminated(IncidentActionInvocation) => "incident.action_invocation.terminated",
    IncidentActionInvocationUpdated(IncidentActionInvocation) => "incident.action_invocation.updated",
    IncidentWorkflowStarted(IncidentWorkflowInstance) => "incident.workflow.started",
    IncidentWorkflowCompleted(IncidentWorkflowInstance) => "incident.workflow.completed",
    ScribeSummaryCreated(ScribeSummary) => "scribe.summary.created",
    ServiceCreated(Service) => "service.created",
    ServiceCustomFieldValuesUpdated(ServiceFieldValues) => "service.custom_field_values.updated",
    ServiceDeleted(Service) => "service.deleted",
    ServiceUpdated(Service) => "service.updated",
    Ping(Ping) => "pagey.ping",
}

impl fmt::Debug for WebhookEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebhookEvent").finish_non_exhaustive()
    }
}
