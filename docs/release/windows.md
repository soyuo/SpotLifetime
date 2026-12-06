# Windows installation and release

Install the NSIS `.exe` or MSI from a SpotLifetime GitHub Release. The in-app updater accepts packages only when they pass verification against the pinned Tauri updater key. This is separate from Authenticode signing, so Windows may still display an unknown-publisher prompt. Obtain installers only from the official repository. The installer targets Windows 10 and 11 x64.

See [signed update operations](signed-updates.md) for updater key custody and release behavior.

The app uses the native Windows title bar and standard system controls. The window is centered, resizable, and has a 1024 x 640 minimum size. Native buttons, inputs, labels, and dialogs support keyboard navigation.

## Data and updates

The SQLite database lives at `%APPDATA%\kr.soyuo.spotlifetime\spotlifetime.sqlite`. Installing a newer version leaves it in place; startup migrations update it transactionally. The first launch after changing the package identifier copies a database from the old `%APPDATA%\com.spotlifetime.app` directory with SQLite backup and keeps the original copy. Uninstall preserves the user database by default. Selecting Delete app data removes it, so export each profile before choosing that option. Export each profile from Settings > Profiles & privacy > Export profile history before uninstalling or moving the data.

There is no automatic updater. Install newer releases manually. PRs and pushes build NSIS and MSI artifacts retained for 14 days. Pushing a `v*` tag matching `src-tauri/tauri.conf.json` creates a GitHub Release with both installers.

## Troubleshooting

- Unknown publisher: the installer is unsigned; verify its repository source.
- Startup failure: apply Windows updates and install Microsoft Edge WebView2 Runtime.
- Import failure: use an unmodified Spotify ZIP or JSON export and review reported invalid rows.
- Backups can contain private listening history; store them accordingly.

## Release checklist

1. Update versions in `package.json`, `src-tauri/tauri.conf.json`, and `src-tauri/Cargo.toml` together.
2. Run frontend build, focused Rust tests, and `cargo check`.
3. Confirm CI builds both installer formats.
4. Push a `v<version>` tag matching the Tauri config.
5. Inspect both release installers and verify their SHA-256 hashes.
6. Install on a clean Windows account, then upgrade over a prior version and confirm exported history remains available.
