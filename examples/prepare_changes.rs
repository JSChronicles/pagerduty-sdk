//! Offline preview only. No requests or credentials.
use pagerduty_sdk::{
    CreateIncidentBody, CreateScheduleBody, CreateServiceBody,
    models::{ScheduleLayer, ScheduleLayerUser, UserReference},
};

fn main() -> Result<(), serde_json::Error> {
    let service = CreateServiceBody::new("Checkout", "EXAMPLE_POLICY");
    let incident = CreateIncidentBody::new("Checkout latency", "EXAMPLE_SERVICE");
    let layer = ScheduleLayer::default()
        .with_name("Primary")
        .with_users(vec![
            ScheduleLayerUser::default().with_user(
                UserReference::default()
                    .with_id("EXAMPLE_USER")
                    .with_type("user_reference"),
            ),
        ])
        .with_start("2027-01-01T00:00:00Z")
        .with_rotation_virtual_start("2027-01-01T00:00:00Z")
        .with_rotation_turn_length_seconds(86400);
    let schedule = CreateScheduleBody::new("Draft rotation", "UTC", vec![layer]);
    println!(
        "{}",
        serde_json::to_string_pretty(&(service, incident, schedule))?
    );
    Ok(())
}
