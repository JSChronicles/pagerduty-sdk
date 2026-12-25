//! Sends events to PagerDuty. Use a test integration.
use pagerduty_sdk::{Alert, Change, Error, EventsClient, Severity};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [action, value] = args.as_slice() else {
        eprintln!("Usage: cargo run --example events -- <trigger|acknowledge|resolve> <dedup-key>");
        eprintln!("       cargo run --example events -- change <summary>");
        return Ok(());
    };
    let events = EventsClient::from_env()?;
    let response = match action.as_str() {
        "trigger" => {
            let mut alert = Alert::new("Example alert", "sdk-example", Severity::Warning);
            alert.dedup_key = Some(value.clone());
            events.trigger(&alert).await?
        }
        "acknowledge" => events.acknowledge(value).await?,
        "resolve" => events.resolve(value).await?,
        "change" => events.change(&Change::new(value)).await?,
        _ => {
            eprintln!("Unknown action");
            return Ok(());
        }
    };
    println!("{}", response.status);
    Ok(())
}
