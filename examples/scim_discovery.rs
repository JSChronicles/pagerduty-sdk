use pagerduty_sdk::{Client, Error};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let client = Client::from_env()?;
    let config = client.scim().service_provider_config().await?;
    println!("SCIM patch support: {}", config["patch"]["supported"]);
    Ok(())
}
