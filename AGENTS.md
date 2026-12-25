# Agent Instructions

Use [Coding Best Practices](https://github.com/JSChronicles/coding-best-practices)
from the [project marketplace](.agents/plugins/marketplace.json) for implementation and review.

For a fresh Codex installation, run these commands from the repository root
and start a new session.

```console
codex plugin marketplace add .
codex plugin add coding-best-practices@pagerduty-sdk
```

- Use `rust-best-practices` for Rust code, Cargo configuration and tests.
- Use `github-actions-best-practices` for GitHub workflows.
- Use `coding-best-practices-router` for mixed or repository-wide work.

Keep public SDK exports in `src/lib.rs` and runnable examples in `examples/`.
Run the [local checks](README.md#local-checks) before handing off changes.
