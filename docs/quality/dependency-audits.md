# Dependency vulnerability audits

GitHub Actions checks the complete `pnpm-lock.yaml` dependency graph and
`src-tauri/Cargo.lock` on pull requests and pushes to `develop` or `main`. The
workflow has read-only repository permissions and does not receive signing
secrets. Frontend advisories at high or critical severity fail CI. The Rust
audit fails on advisories except for the two medium findings listed below;
unmaintained-crate notices are printed for review.

Run the same checks locally:

```powershell
pnpm install --frozen-lockfile
pnpm audit --audit-level=high
cargo install cargo-audit --version 0.23.0 --locked
cargo audit --file src-tauri/Cargo.lock --ignore RUSTSEC-2026-0459 --ignore RUSTSEC-2023-0071
```

## Reviewed Rust advisories

These explicit `--ignore` options are severity-threshold exceptions, not claims
that the advisories are fixed. Review them again when their dependency chains
change or patched compatible releases become available. Any additional
unignored RustSec vulnerability fails the audit step.

| Advisory | Locked dependency | Severity and review |
| --- | --- | --- |
| `RUSTSEC-2026-0459` | `libsqlite3-sys 0.30.1` | Medium. RustSec reports a crafted database and sibling WAL file can expose stale process memory. This dependency is shared by the app's `rusqlite` and SQLx SQLite paths. It remains an explicit exception below the CI failure threshold and requires follow-up when the SQLite wrapper dependency chain can move to patched `libsqlite3-sys >=0.39.0`. |
| `RUSTSEC-2023-0071` | `rsa 0.9.10` | Medium. The lockfile includes this crate, but it is not present in the application's selected Cargo feature graph (`cargo tree --manifest-path src-tauri/Cargo.toml --target all -i rsa@0.9.10` reports no active path). It remains visible here because `cargo audit` evaluates lockfile entries, including optional dependencies. Reassess if SQLx features change. |

The current RustSec scan also reports unmaintained notices for `chrono`,
`zbus_names`, `zvariant`, and `zvariant_derive`, with no fixed upgrade listed.
These are emitted as warnings and are not suppressed by the CI command.

## Triage and remediation

For each new advisory, record its ID, severity, affected lockfile entry, active
dependency path, and available patched version. Update the narrowest compatible
dependency chain, then run the audit and relevant application tests. If a finding
cannot be fixed immediately, keep the scan output visible, document why it is
below the gate and what would change its disposition, and add a follow-up issue.
Do not add an ignore flag without documenting its rationale here.
