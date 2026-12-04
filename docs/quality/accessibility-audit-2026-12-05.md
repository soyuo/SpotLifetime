# Accessibility audit — 2026-12-05

## Scope

Reviewed the onboarding flow through Appearance, Data Setup, and Spotify Connection, then the Settings screen in a 1440×950 Chrome session using the production build. Checked visible buttons, inputs, selects, textareas, and progress indicators for accessible names; checked keyboard focus and the primary action’s computed text/background contrast.

## Findings

- No visible interactive control lacked an accessible name in the reviewed screens.
- The Spotify client ID input is named by its visible label. The import progress indicator and replay period control use localized accessible labels. Decorative library navigation symbols are hidden from assistive technology.
- Tabbing from the page exposed a 2px solid green focus outline on the focused button.
- The primary onboarding button uses `#121212` text on `#1ED760`, measured at 9.76:1 contrast.
- The browser session produced no uncaught page errors while moving through onboarding and Settings.

## Limits

The browser run cannot invoke native Tauri dialogs or start an actual local import, so the import progress/result states and native dialogs were not exercised end to end. This was a focused control-name and visual-focus audit, not a full screen-reader or WCAG conformance assessment.
