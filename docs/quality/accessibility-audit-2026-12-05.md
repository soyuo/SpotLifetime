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

## Keyboard dialog follow-up — 2026-12-06

The custom catalog-detail, reconciliation-preview, and history-export dialogs now share tested initial focus, Tab and Shift+Tab containment, Escape dismissal, and focus restoration. The reusable behavior also supports dialogs that must remain open on Escape. Native operating-system dialogs retain their platform behavior.

The automated hook tests verify keyboard behavior and dialog naming semantics, but this follow-up did not complete a screen-reader compatibility review or a full WCAG AA assessment. Those remain separate verification work.

The Figma references reviewed were Track Detail (`15:956`) and Data Integrity (`29:4906`). Track Detail is designed as a full-page view, while the current application uses an existing modal overlay; this keyboard-focused change preserves that presentation and does not claim to resolve the separate layout difference.
## Listening chart alternatives — 2026-12-06

The overview yearly activity chart keeps its compact visual form and now provides an expandable semantic table with year, listening time, and play counts. The daily heatmap exposes date/minute labels for each grid cell and an expandable table with every day, listening time, and play count; this gives the color scale a non-color alternative.

The detailed analytics bars already expose labeled values as list items, and its weekday/hour heatmap exposes labeled grid cells. This change does not constitute a full screen-reader compatibility review or WCAG AA assessment.
