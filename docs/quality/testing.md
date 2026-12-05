# Frontend tests

Run the automated frontend suite on Windows or another supported development platform:

```powershell
pnpm install --frozen-lockfile
pnpm test
pnpm test:query-cache
pnpm build
```

The Vitest suite uses jsdom and synthetic fixtures. Library workflow tests mock Tauri IPC at the application boundary, so they verify rendered behavior and the commands/filters sent by the UI without opening a real user database. Rust unit and integration tests remain responsible for persistence, imports, cancellation, backup, and restore behavior.

GitHub Actions runs both frontend test commands and the production build on pull requests. Do not use personal listening history or credentials in fixtures.
