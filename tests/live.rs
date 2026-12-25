//! Opt-in smoke checks. Run only with credentials for a dedicated test account.
use pagerduty_sdk::{Client, Error};

#[tokio::test]
#[ignore = "requires PAGERDUTY_TEST_TOKEN"]
async fn read_only_rest() -> Result<(), Error> {
    let token = std::env::var("PAGERDUTY_TEST_TOKEN").map_err(|_| Error::InvalidToken)?;
    let client = Client::new(&token)?;
    client.users().page(0, 1).await?;
    client
        .typed()
        .list_incidents()
        .query(&[("limit", 1)])
        .send()
        .await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires PAGERDUTY_TEST_TOKEN and SCIM access"]
async fn read_only_scim() -> Result<(), Error> {
    let token = std::env::var("PAGERDUTY_TEST_TOKEN").map_err(|_| Error::InvalidToken)?;
    let client = Client::new(&token)?;
    client.scim().users().page(1, 1).await?;
    client.scim().service_provider_config().await?;
    Ok(())
}
