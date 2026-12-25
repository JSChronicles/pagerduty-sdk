//! Generated REST objects. Partial records omit fields. Unknown keys survive in `extra`.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[cfg(feature = "incidents")]
/// Lifecycle status of a REST incident.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IncidentStatus {
    Triggered,
    Acknowledged,
    Resolved,
}

macro_rules! models {
    ($(#[$gate:meta] $name:ident { $($field:ident $setter:ident: $ty:ty => $key:literal,)* })*) => {
        $(
            #[$gate]
            #[derive(Default, Clone, Deserialize, Serialize)]
            #[non_exhaustive]
            pub struct $name {
                $(
                    #[serde(rename=$key, skip_serializing_if="Option::is_none")]
                    pub $field: Option<$ty>,
                )*
                #[serde(flatten)]
                pub extra: Map<String, Value>,
            }

            #[$gate]
            impl std::fmt::Debug for $name {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    f.debug_struct(stringify!($name)).finish_non_exhaustive()
                }
            }

            #[$gate]
            impl $name {
                $(
                    #[must_use]
                    pub fn $setter(mut self, field: impl Into<$ty>) -> Self {
                        self.$field = Some(field.into());
                        self
                    }
                )*
            }
        )*
    }
}
include!("model_defs.rs");

#[cfg(feature = "incidents")]
impl CreateIncidentBody {
    /// Construct a new incident on the given service.
    pub fn new(title: &str, service_id: &str) -> Self {
        let service = ServiceReference::default()
            .with_type("service_reference")
            .with_id(service_id);
        Self::default().with_incident(
            CreateIncidentBodyIncident::default()
                .with_type("incident")
                .with_title(title)
                .with_service(service),
        )
    }
}

#[cfg(feature = "services")]
impl CreateServiceBody {
    /// Construct a service assigned to an escalation policy.
    pub fn new(name: &str, policy_id: &str) -> Self {
        let policy = EscalationPolicyReference::default()
            .with_type("escalation_policy_reference")
            .with_id(policy_id);
        Self::default().with_service(
            Service::default()
                .with_type("service")
                .with_name(name)
                .with_escalation_policy(policy),
        )
    }
}

#[cfg(feature = "schedules")]
impl CreateScheduleBody {
    /// Construct a schedule with its rotation layers.
    pub fn new(name: &str, zone: &str, layers: Vec<ScheduleLayer>) -> Self {
        Self::default().with_schedule(
            Schedule::default()
                .with_type("schedule")
                .with_name(name)
                .with_time_zone(zone)
                .with_schedule_layers(layers),
        )
    }
}
