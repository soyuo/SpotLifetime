# Windows desktop lifecycle

SpotLifetime keeps the tray icon available while the application is running. Left-clicking the icon opens a tray panel above the icon with lifetime and today listening totals, the live tracking status, and the actions to open the dashboard, start or pause Spotify tracking, import data, open Settings, and quit. The panel closes when it loses focus. Right-clicking the icon opens the same actions as a native menu.

Closing the main window exits the application by default. When **Minimize to tray on close** is enabled, closing hides the window and leaves the tracker available. **Quit SpotLifetime** in the tray menu always exits. Spotify tracking remains opt-in and captured time remains estimated.

**Launch on startup** registers SpotLifetime for the current Windows user. Startup launches with `--autostart` and hides the window to the tray. The single-instance handler focuses the existing window when another launch is attempted. Window size, position, and maximized state are restored without restoring hidden visibility.

Keyboard shortcuts are available while the application window is focused:

- `Ctrl+K`: focus library search.
- `Ctrl+O`: open the history import flow.
- `Ctrl+,`: open Settings.
- `Ctrl+Q`: exit SpotLifetime.

When an import finishes or Spotify tracking needs attention while the window is hidden, SpotLifetime sends an operating-system notification with the result or the next action. Database imports remain transactional, so an interrupted import cannot leave partially committed rows.
