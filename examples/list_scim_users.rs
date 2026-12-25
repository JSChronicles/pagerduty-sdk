use pagerduty_sdk::{Client, Error};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let client = Client::from_env()?;
    for user in client.scim().users().list().await? {
        println!(
            "{}\t{}",
            user.id,
            user.display_name.as_deref().unwrap_or_default()
        );
    }
    Ok(())
}
