use pagerduty_sdk::{Client, Error};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let client = Client::from_env()?;
    let page = client
        .rest()
        .list_incidents()
        .query(&[("statuses[]", "triggered"), ("limit", "10")])
        .send()
        .await?;
    let incidents = page["incidents"]
        .as_array()
        .ok_or(Error::InvalidResponse("missing incidents"))?;
    println!("{} triggered incidents on this page", incidents.len());
    Ok(())
}
