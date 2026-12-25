#![cfg(feature = "webhook-receiver")]

use pagerduty_sdk::{Webhook, WebhookError, WebhookEvent, WebhookVerifier};
use serde_json::{Value, json};

const BODY:&[u8] = br#"{"event":{"id":"E1","event_type":"incident.triggered","resource_type":"incident","occurred_at":"2026-01-02T00:00:00Z","agent":null,"client":{"name":"Test"},"data":{"type":"incident","id":"I1","title":"Example","service":{"id":"S1"},"future":42}}}"#;
// Independent HMAC-SHA256 fixture generated with Node's crypto.createHmac.
const SIGNATURE: &str = "v1=f9f572d8a2b294174ac37548a7b4a842505ca5409451d0054f6c43f217e8082d";

#[test]
fn authenticates_original_bytes_and_routes_the_event() {
    let verifier = WebhookVerifier::new("fixture-key").unwrap();
    let header = format!("v2=ignored, v1={}, {SIGNATURE}", "0".repeat(64));
    let delivery = verifier.verify_and_parse(BODY, &header).unwrap();
    assert_eq!(delivery.id, "E1");
    assert!(delivery.agent.is_none());
    assert_eq!(delivery.client.unwrap().name.as_deref(), Some("Test"));
    let WebhookEvent::IncidentTriggered(incident) = delivery.event else {
        panic!("incorrect route")
    };
    assert_eq!(incident.title.as_deref(), Some("Example"));
    assert_eq!(incident.service.as_ref().unwrap().id.as_deref(), Some("S1"));
    assert_eq!(incident.extra["future"], 42);
    assert!(!format!("{incident:?}").contains("Example"));
}

#[test]
fn rejects_wrong_keys_changed_bytes_and_missing_or_malformed_headers_before_parsing() {
    assert!(matches!(
        WebhookVerifier::new(""),
        Err(WebhookError::EmptySecret)
    ));
    let verifier = WebhookVerifier::new("fixture-key").unwrap();
    let mut changed = BODY.to_vec();
    changed.push(b'\n');
    assert_eq!(
        verifier.verify(&changed, SIGNATURE),
        Err(WebhookError::InvalidSignature)
    );
    assert_eq!(
        WebhookVerifier::new("wrong")
            .unwrap()
            .verify(BODY, SIGNATURE),
        Err(WebhookError::InvalidSignature)
    );
    for header in [
        "",
        "v1=",
        "v1=abcd",
        &SIGNATURE.replace("v1=", "v2="),
        &format!("v1={}", "é".repeat(32)),
    ] {
        assert_eq!(
            verifier.verify(BODY, header),
            Err(WebhookError::InvalidSignature)
        );
    }
    assert_eq!(
        verifier
            .verify_and_parse(b"invalid", SIGNATURE)
            .unwrap_err(),
        WebhookError::InvalidSignature
    );
    for invalid in [
        b"{}".as_slice(),
        b"not json",
        br#"{"event":{"event_type":"incident.triggered"}}"#,
    ] {
        assert_eq!(
            Webhook::parse_unverified(invalid).unwrap_err(),
            WebhookError::InvalidPayload
        );
    }
}

fn delivery(name: &str, data: Value) -> Webhook {
    serde_json::from_value(json!({"event":{
        "id":"EV1","event_type":name,"resource_type":name.split('.').next().unwrap(),
        "occurred_at":"2026-01-01T00:00:00Z","data":data
    }}))
    .unwrap()
}

#[test]
fn routes_every_documented_event_and_test_ping() {
    let types = [
        ("incident.acknowledged", "incident"),
        ("incident.annotated", "incident_note"),
        (
            "incident.conference_bridge.updated",
            "incident_conference_bridge",
        ),
        (
            "incident.custom_field_values.updated",
            "incident_field_values",
        ),
        ("incident.delegated", "incident"),
        ("incident.escalated", "incident"),
        ("incident.incident_type.changed", "incident"),
        ("incident.priority_updated", "incident"),
        ("incident.reassigned", "incident"),
        ("incident.reopened", "incident"),
        ("incident.resolved", "incident"),
        ("incident.responder.added", "incident_responder"),
        ("incident.responder.replied", "incident_responder"),
        ("incident.role.assigned", "incident_role_assignment"),
        ("incident.service_updated", "incident"),
        ("incident.status_update_published", "incident_status_update"),
        ("incident.task.completed", "incident_task"),
        ("incident.task.created", "incident_task"),
        ("incident.task.updated", "incident_task"),
        ("incident.triggered", "incident"),
        ("incident.unacknowledged", "incident"),
        (
            "incident.action_invocation.created",
            "incident_action_invocation",
        ),
        (
            "incident.action_invocation.terminated",
            "incident_action_invocation",
        ),
        (
            "incident.action_invocation.updated",
            "incident_action_invocation",
        ),
        ("incident.workflow.started", "incident_workflow_instance"),
        ("incident.workflow.completed", "incident_workflow_instance"),
        ("scribe.summary.created", "scribe_summary"),
        ("service.created", "service"),
        (
            "service.custom_field_values.updated",
            "service_field_values",
        ),
        ("service.deleted", "service"),
        ("service.updated", "service"),
        ("pagey.ping", "ping"),
    ];
    assert_eq!(WebhookEvent::TYPES.len(), types.len());
    for (name, kind) in types {
        let event = delivery(name, json!({"type":kind})).event;
        assert_eq!(event.event_type(), name);
        assert!(!matches!(event, WebhookEvent::Unknown { .. }));
    }
}

#[test]
fn preserves_new_events_and_handles_nullable_or_nested_data() {
    let future = delivery("incident.future", json!({"new":1})).event;
    assert!(
        matches!(future,WebhookEvent::Unknown{event_type,data} if event_type=="incident.future" && data["new"]==1)
    );
    let failure = delivery(
        "scribe.summary.created",
        json!({"meeting_summary":null,"error":"unavailable"}),
    );
    assert!(
        matches!(failure.event,WebhookEvent::ScribeSummaryCreated(s) if s.meeting_summary.is_none() && s.error.is_some())
    );
    let service = delivery(
        "service.custom_field_values.updated",
        json!({"service":{"id":"S1"},"changed_custom_fields":[{"value":["a","b"]}]}),
    );
    let WebhookEvent::ServiceCustomFieldValuesUpdated(fields) = service.event else {
        panic!("wrong service payload")
    };
    assert_eq!(
        fields.changed_custom_fields.unwrap()[0]
            .value
            .as_ref()
            .unwrap()[1],
        "b"
    );
}
