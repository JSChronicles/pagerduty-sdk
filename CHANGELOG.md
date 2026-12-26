# Changelog

<!-- version list -->

## v0.4.0 (2026-12-26)

### Features

- Support custom HTTPS endpoints for REST and SCIM
  ([#18](https://github.com/JSChronicles/pagerduty-sdk/pull/18),
  [`8bb9cba`](https://github.com/JSChronicles/pagerduty-sdk/commit/8bb9cbadddfca6b994c1dfb22c3102152cdff19d))

### Breaking Changes

- Replace Region with Endpoint for REST and SCIM and rename Client::with_region to
  Client::with_endpoint. Events still uses Region.


## v0.3.1 (2026-12-26)

### Bug Fixes

- Preserve server errors for invalid or repeated Retry-After headers
  ([#16](https://github.com/JSChronicles/pagerduty-sdk/pull/16),
  [`19c98d5`](https://github.com/JSChronicles/pagerduty-sdk/commit/19c98d56e7eb52cc555c961846ed1aa6acf532e5))


## v0.3.0 (2026-12-25)

### Bug Fixes

- Correct the release line for Cargo feature selection
  ([#13](https://github.com/JSChronicles/pagerduty-sdk/pull/13),
  [`910ce28`](https://github.com/JSChronicles/pagerduty-sdk/commit/910ce28cf7a7376c8764fc6bd4838adce8dd9580))

### Breaking Changes

- Consumers using default-features = false must enable full or select the resources they use.


## v0.2.2 (2026-12-25)

Consumers using `default-features = false` must enable `full` or select the
resources they use. This change first shipped in 0.2.2.

### Features

- Receive Webhooks v3 and select SDK resources with Cargo features
  ([#12](https://github.com/JSChronicles/pagerduty-sdk/pull/12),
  [`ac8debc`](https://github.com/JSChronicles/pagerduty-sdk/commit/ac8debc6cfe8672e301b0ca1e8458d345f7cded0))
- Select the REST `Accept` header per operation, including the v3 schedule audit exception.


## v0.2.1 (2026-12-25)

### Bug Fixes

- Point the PagerDuty SDK installation example at the 0.2 release line
  ([#6](https://github.com/JSChronicles/pagerduty-sdk/pull/6),
  [`67f0ba1`](https://github.com/JSChronicles/pagerduty-sdk/commit/67f0ba106e935a769ecad138be27042c8419e583))


## [0.2.0](https://github.com/JSChronicles/pagerduty-sdk/compare/v0.1.1...v0.2.0) (2026-12-25)


### Features

* expose the SDK version for diagnostics ([ba7f533](https://github.com/JSChronicles/pagerduty-sdk/commit/ba7f533df598372b6368881c1d315f886d8eab30))

## [0.1.1](https://github.com/JSChronicles/pagerduty-sdk/compare/v0.1.0...v0.1.1) - 2026-12-25

### Other

- use the exact pagerduty-sdk repository name in the license section
- automate crate releases through Release-plz pull requests

## [0.1.0] - 2026-12-25

- Generate REST models and typed requests, including builders and automatic offset and cursor pagination.
- Add SCIM provisioning, patch, replacement and discovery methods.
- Add configurable timeouts, user agents, bounded GET retries, error categories and optional tracing.
- Check upstream schema changes weekly and add opt-in read-only integration tests.
- Add 477 REST request builders generated from PagerDuty's OpenAPI schema.
- Support Events v2 trigger, acknowledge, resolve and change events in US and EU regions.
- Add an async PagerDuty REST client with API key and OAuth authentication.
- Support user listing, search, lookup and deletion in US and EU accounts.
- Add SCIM user listing, filtering, one-based pagination, lookup and deletion.
- List teams, services and escalation policies with offset pagination.
