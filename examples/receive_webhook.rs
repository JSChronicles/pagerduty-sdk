use pagerduty_sdk::{WebhookEvent, WebhookVerifier};
use std::io::Read;

// Feed the original POST body on stdin and the signature header via the environment.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let secret = std::env::var("PAGERDUTY_WEBHOOK_SECRET")?;
    let signature = std::env::var("PAGERDUTY_WEBHOOK_SIGNATURE")?;
    let mut body = Vec::new();
    std::io::stdin().read_to_end(&mut body)?;
    let delivery = WebhookVerifier::new(secret)?.verify_and_parse(&body, &signature)?;
    match delivery.event {
        WebhookEvent::IncidentTriggered(_) => println!("Incident triggered"),
        WebhookEvent::Unknown { .. } => println!("Unknown event"),
        _ => println!("Other known event"),
    }
    Ok(())
}
