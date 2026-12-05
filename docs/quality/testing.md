# Frontend tests

Run the automated frontend suite on Windows or another supported development platform:

```powershell
pnpm install --frozen-lockfile
pnpm test
pnpm test:query-cache
pnpm build
cargo test --manifest-path src-tauri/Cargo.toml --lib
```

The Vitest suite uses jsdom and synthetic fixtures. Library workflow tests mock Tauri IPC at the application boundary, so they verify rendered behavior and the commands/filters sent by the UI without opening a real user database. Rust unit and integration tests cover persistence, imports, cancellation, backup, and restore behavior. `ipc_workflow_tests::native_ipc_backup_restore_reopen_preserves_imported_profile` exercises native overview, backup, and restore commands through Tauri's mock IPC runtime, then reconnects to the isolated database and verifies the restored records. The import itself uses the production database import service because the production import command requires a concrete desktop `AppHandle`, which Tauri's mock runtime cannot provide.

Global Search opens with Ctrl+K or the shell search control. It waits 180 ms after typing, then requests at most five tracks, artists, and albums each for the active profile. Page, settings, and import/export results are local labels and do not trigger catalog queries. Selecting Appearance scrolls to its Settings section; import and export actions open the existing Data Management flows. Recent queries are stored per profile in local storage, limited to eight entries, and can be cleared from the palette.

GitHub Actions runs both frontend test commands and the production build on pull requests. Do not use personal listening history or credentials in fixtures.

Custom application dialogs use `useDialogFocus` to move focus into the open dialog, keep Tab and Shift+Tab within it, dismiss on Escape when allowed, and return focus to the opener. The hook tests cover those behaviors and the non-dismissible Escape case. Native Tauri file and message dialogs are provided by the operating system and are outside this hook.
