# SpotLifetime

SpotLifetime is a local-first desktop app for exploring your complete Spotify listening history. It imports Spotify Extended Streaming History, stores data locally in SQLite, and is designed to work offline. Spotify API support for live tracking is optional and planned for a later phase.

## Development

Requirements: Node.js 24, pnpm 12, Rust stable, and the platform prerequisites for Tauri 2.

```sh
pnpm install
pnpm tauri dev
```

`pnpm build` checks TypeScript and builds the web frontend. `cargo check --manifest-path src-tauri/Cargo.toml` checks the desktop backend. Application data and SQLite database are stored in the operating system app data directory.
