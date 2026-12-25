use pagerduty_sdk::{Client, Error, IncidentStatus};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let incidents = Client::from_env()?
        .incidents()
        .list()
        .status(IncidentStatus::Triggered)
        .send()
        .await?;
    println!("{} triggered incidents across all pages", incidents.len());
    Ok(())
}
