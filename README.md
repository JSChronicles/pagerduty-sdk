# pagerduty-sdk

[![Rust CI](https://github.com/JSChronicles/pagerduty-sdk/actions/workflows/rust.yaml/badge.svg)](https://github.com/JSChronicles/pagerduty-sdk/actions/workflows/rust.yaml)

An unofficial asynchronous Rust client for the PagerDuty
[REST](https://docs.pagerduty.com/developer/api/reference/rest),
[Events v2](https://docs.pagerduty.com/developer/api/reference/events-v2),
[Webhooks v3](https://docs.pagerduty.com/developer/webhooks-overview) and
[SCIM](https://docs.pagerduty.com/developer/api/reference/scim/users/list-users) APIs.
The HTTP clients use Tokio. Webhook verification works without an async runtime.

## Quick start

Run `cargo add pagerduty-sdk` to install the latest release. See
[crates.io](https://crates.io/crates/pagerduty-sdk) for available releases
and [docs.rs](https://docs.rs/pagerduty-sdk) for the API reference.

```toml
[dependencies]
pagerduty-sdk = "0.4.0"
tokio = { version = "1", features = ["macros", "rt"] }
```

Set `PAGERDUTY_API_TOKEN` through your secret manager. The example reads
from the US API and prints user IDs and names. Keep its output private.

```rust
use pagerduty_sdk::{Client, Error};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let client = Client::from_env()?;
    for user in client.users().list().await? {
        println!("{}\t{}", user.id, user.name.as_deref().unwrap_or_default());
    }
    Ok(())
}
```

Run the [read-only example](examples/list_users.rs) with
`cargo run --locked --example list_users`. It lists users in your PagerDuty account.
Use `Client::with_endpoint(key, Endpoint::Eu)` for an EU API key or
`Client::with_bearer(token, endpoint)` for OAuth. Reuse the client across calls.

### REST endpoints

When migrating from 0.3.1, replace `Region::Us` and `Region::Eu` in REST and
SCIM calls with `Endpoint::Us` and `Endpoint::Eu`. Rename `Client::with_region`
to `Client::with_endpoint`. Events still uses `Region`.

For another region, supply the HTTPS origin provided for your account.
Only use an origin you trust to receive your credentials. The SDK checks
the URL syntax but cannot verify that PagerDuty operates the host.

```rust
use pagerduty_sdk::{ClientConfig, Endpoint};

let config = ClientConfig::default();
let origin = "https://api.example.org:8443/"; // Replace with your trusted origin.
let api = config.token(&api_key, Endpoint::custom(origin)?)?;
let oauth = config.bearer(&access_token, Endpoint::custom(origin)?)?;
```

The port and trailing slash are optional. Credentials in the URL, non-root
paths, queries and fragments return `Error::InvalidConfig` without a regional
fallback. REST and SCIM on this client share the origin, including retries and
pagination. Redirects are never followed. Events clients remain separate.

## Cargo features

The default `full` feature includes REST, SCIM, Events and Webhooks. Enable
`tracing` separately.

To build only the webhook receiver, disable the default features and enable
`webhook-receiver`.

```toml
[dependencies.pagerduty-sdk]
version = "0.4.0"
default-features = false
features = ["webhook-receiver"]
```

| Feature | Includes |
| --- | --- |
| `rest` | All REST resources and webhook subscription management |
| `rest-core` | Shared REST client, request builders and abilities endpoints |
| `users`, `teams`, `incidents`, `services`, `schedules`, `escalation-policies`, `analytics` | Each selects its REST paths and dependent models, including both schedule API versions for `schedules` |
| `scim` | SCIM user and discovery operations |
| `events` | Events v2 sender |
| `webhook-receiver` | Webhooks v3 payloads, routing and verification without an HTTP client |
| `webhook-subscriptions` | REST subscription management, test pings and webhook OAuth clients |
| `webhooks` | Receiver and subscription management together |
| `tracing` | Optional diagnostics alongside a selected API |

Features combine additively. For example, `features = ["users", "teams", "scim"]`
selects user and team inventory plus provisioning. REST features follow the
top-level URL resource. Use `rest` for resources without a separate flag.
With all defaults disabled and no features selected, only `SDK_VERSION` is exported.

## Webhooks v3

Use `client.typed().list_webhook_subscriptions().all().await?` to list
subscriptions. Store the signing secret returned on creation in your secret
manager. Use a separate verifier per subscription. Your HTTP handler supplies
the original body bytes and the `X-PagerDuty-Signature` header.

```rust
use pagerduty_sdk::{WebhookEvent, WebhookVerifier};

let verifier = WebhookVerifier::new(signing_secret)?;
let delivery = verifier.verify_and_parse(raw_body, signature_header)?;
match delivery.event {
    WebhookEvent::IncidentTriggered(incident) => {
        // Use delivery.id to deduplicate before applying side effects.
        let incident_id = incident.id.as_deref();
    }
    WebhookEvent::Ping(_) => { /* subscription test */ }
    WebhookEvent::Unknown { .. } => { /* future event type */ }
    _ => {}
}
```

Verification checks the [v1 HMAC-SHA256 signature](https://docs.pagerduty.com/developer/verifying-webhook-signatures)
before parsing and accepts any matching v1 entry during secret rotation.
Do not reformat JSON or normalize whitespace before verification. A valid
signature does not prevent replay. Keep a persistent record of processed
event IDs and acknowledge successful deliveries from your HTTP handler.
Use `Webhook::parse_unverified` only with trusted input.

The [receiver example](examples/receive_webhook.rs) reads a single delivery
from stdin with `PAGERDUTY_WEBHOOK_SECRET` and `PAGERDUTY_WEBHOOK_SIGNATURE`
in the environment. It starts no server. Run it with
`cargo run --locked --no-default-features --features webhook-receiver --example receive_webhook`.

## REST operations

The SDK selects `Accept` from the OpenAPI definition for each operation.
For example, [listing v3 schedules](https://docs.pagerduty.com/developer/api/reference/rest/schedules_v3/list-schedules-v3)
uses reqwest's default `*/*`, while [listing v3 schedule audit records](https://docs.pagerduty.com/developer/api/reference/rest/schedules_v3/list-schedules-audit-records-v3)
uses `application/vnd.pagerduty+json;version=2`.

Choose `client.typed()` for generated Rust request and response types or
`client.rest()` for raw JSON. Both expose the same 477 operations.

```rust
use pagerduty_sdk::{CreateIncidentBody, IncidentStatus};

let incidents = client.incidents().list()
    .status(IncidentStatus::Triggered)
    .send().await?;
let services = client.typed().list_services().all().await?;
let page = client.typed().list_incidents().query(&[("limit", 10)]).send().await?;

// Prepare the request. Calling send() would create an incident in PagerDuty.
let body = CreateIncidentBody::new("Elevated latency", "SERVICE_ID");
let request = client.typed().create_incident()
    .from_email("responder@example.org").body(&body);
```

Use `.send()` on a generated request to fetch one response. For GET responses
with one array, `.all()` follows standard `offset`/`more` or `next_cursor` pages
and collects the results in memory. For multiple arrays specify the field,
for example `client.rest().list_users().all::<models::User>("users").await?`.
Use individual requests for specialized pagination such as analytics reports.

Generated types live in `pagerduty_sdk::models`. Fields are optional to
support partial responses. Use `Default` and the `with_*` setters to build
objects. Unknown fields are preserved in `extra`. Ambiguous unions and
unspecified schemas use JSON values. The generated types do not enforce
all server-side constraints. Use raw JSON for explicit nulls.

Run `cargo run --locked --example prepare_changes` for an offline preview of
incident, service and schedule bodies. The [triggered incident example](examples/triggered_incidents.rs)
reads all matching incidents from your account.

### Raw JSON and CSV

`client.rest()` exposes 477 named operations. Each method takes the path
parameters in URL order. Pass query parameters, a From address or the complete
JSON body as needed. The request runs only when you call `send().await`.

```rust
let page = client.rest().list_incidents()
    .query(&[("statuses[]", "triggered"), ("limit", "10")])
    .send().await?;
let alert = client.rest().get_incident_alert("P123", "A123").send().await?;
```

These builders return a single response as `serde_json::Value`, or JSON null
for an empty response when using `.send()`.
Use `.from_email(address)` for the From header and `.json(&body)` for a
serializable request. For enrichment CSV uploads use `.csv(contents)`.
When creating an enrichment schema from CSV, include a filename using
`.query(&[("filename", "teams.csv")])` before `.csv(contents)`.
PagerDuty validates the required query parameters and request body.
See the [read-only example](examples/list_incidents.rs) or run
`cargo doc --no-deps --open` and browse `Rest` for all methods.

## Events API v2

Set `PAGERDUTY_ROUTING_KEY` to an integration routing key. The Events client
uses a separate connection pool and sends the key in the JSON body.
Use `EventsClient::with_region(key, Region::Eu)` for an EU integration.

```rust
use pagerduty_sdk::{Alert, EventsClient, Severity};

let events = EventsClient::from_env()?;
let alert = Alert::new("Queue stalled", "worker-1", Severity::Error);
let response = events.trigger(&alert).await?;
```

Triggering can page responders. Save the returned `response.dedup_key` for
`events.acknowledge(&key).await` and `events.resolve(&key).await`. You can
also set `alert.dedup_key` before triggering. To record a deployment use
`events.change(&Change::new("Deployed v2")).await`. HTTP 202 confirms
acceptance for processing. The [Events example](examples/events.rs) sends
an event to PagerDuty only when you specify an action.

## REST inventory and user cleanup

- `users()`, `teams()`, `services()` and `escalation_policies()` support
  `list().await` for all pages or `page(offset, limit).await` for a single page.
  Start at zero and follow `next_offset` until it is absent.
- `users().search(query).await` may return partial matches. Verify the exact
  user with `users().get(id).await` before planning a removal.
- `users().delete(id).await` requests deletion immediately. Keep dry-run
  planning and approval in the caller. Only a 204 response confirms deletion.
  Assigned incidents can block removal. Review [PagerDuty offboarding](https://support.pagerduty.com/docs/offboarding).
- Scoped OAuth needs `users.read` for inventory and `users.write` for deletion.
  Use a read-only token for routine inventory.

## SCIM user inventory and cleanup

Use the same client and Tokio runtime for both APIs. Run the read-only
[SCIM example](examples/list_scim_users.rs) with
`cargo run --locked --example list_scim_users` to list users in your account.

```rust
let directory = client.scim().users();
let users = directory.list().await?;
let matches = directory.filter(r#"userName eq "a@example.org""#).await?;
```

For discovery, `client.scim()` provides `service_provider_config()`,
`resource_types()`, `schemas()` and `schema(urn)`. See the
[read-only discovery example](examples/scim_discovery.rs).

Use `ScimProfile::new(user_name, display_name)` with `directory.create(&profile)`
or `directory.update(id, &profile)`. Use `directory.patch(id, &operations)`
with a slice of `ScimPatch` values. Update and patch return `None` for HTTP 204.
**Setting active to false deletes the PagerDuty user.** Provisioning can
consume a license. Only send approved changes.

- Pass a SCIM filter expression on `userName` or `externalId`. The SDK URL-encodes it.
- For one page, call `directory.page(1, 100).await` and follow `next_start_index`.
  SCIM starts at one. The SDK accepts page sizes from 1 to 100.
- Verify the SCIM resource with `directory.get(id).await` before removal.
  Use the returned SCIM `id` for `directory.delete(id).await`. Keep approval
  in the caller. This sends a [SCIM deletion request](https://docs.pagerduty.com/developer/api/reference/scim/users/delete-user).

## Request behavior

The US REST base is `https://api.pagerduty.com`. SCIM uses
`https://api.pagerduty.com/scim/v2` and Events uses `https://events.pagerduty.com/v2`.
Requests time out after 30 seconds by default. Redirects are disabled.
Retries are opt-in and limited to GET responses with HTTP 429 or 503.

```rust
use pagerduty_sdk::{ClientConfig, Endpoint};
use std::time::Duration;

let client = ClientConfig::default()
    .timeout(Duration::from_secs(15))
    .user_agent("inventory/1.0")?
    .read_retries(2, Duration::from_secs(10))
    .token(&token, Endpoint::Us)?;
```

The timeout applies to each attempt. The SDK accepts seconds or an HTTP date
in `Retry-After`. It returns the error immediately if the delay exceeds the
configured maximum or the header is invalid or repeated. Without the header,
delays start at one second and double up to 64 seconds. Writes are never retried.
Use `error.api_failure()` to inspect the failure category, status, optional
code and retry delay. The optional Cargo feature `tracing` emits debug events
with status, attempt number and SCIM flag. Install a subscriber in your app.
Inspect `Error::ScimApi` for HTTP status and optional retry delay.
For REST and Events errors inspect `Error::Api` for HTTP status, optional numeric code and
retry delay. After a transport failure during deletion, check the user state
before deciding whether to retry. Treat returned user data as private.

## Regenerating REST methods

The generated [operations](src/operations.rs), [models](src/model_defs.rs)
and [typed methods](src/typed_operations.rs) are checked in. Normal builds
need no schema download or Node.js installation. With Node.js 22+ run
`node scripts/schemas.mjs check` to compare [the pinned revision](scripts/schema-revision.txt)
with PagerDuty's REST, SCIM and Events v2 schemas. The Rust workflow checks
schemas only on manual runs. Run `node scripts/schemas.mjs update FULL_COMMIT_SHA`
to update the pin and regenerate REST code. Review SCIM and Events changes
manually. To regenerate from a local file, run
`node scripts/generate-rest.mjs path/to/openapiv3.json`.
When upgrading, review the generated changes and update the expected count
in `src/rest.rs` and this README.

## Local checks

The test suite uses a loopback HTTP server and requires no credentials.
For opt-in read-only checks against a US test account, set
`PAGERDUTY_TEST_TOKEN` through a secret manager and run
`cargo test --locked --test live -- --ignored`. These checks require REST
and SCIM read access. They do not submit events or modify account data.

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo doc --locked --all-features --no-deps
cargo build --locked --release
```

See [contributing](docs/CONTRIBUTING.md) and [security](docs/SECURITY.md).

## License

pagerduty-sdk is licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or [https://www.apache.org/licenses/LICENSE-2.0](https://www.apache.org/licenses/LICENSE-2.0))
- MIT license ([LICENSE-MIT](LICENSE-MIT) or [https://opensource.org/licenses/MIT](https://opensource.org/licenses/MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in pagerduty-sdk by you, as defined in the Apache-2.0 license,
shall be dually licensed as above, without any additional terms or conditions.
