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

## Automated accessibility follow-up — 2026-12-06

Added axe-core checks to the first-run welcome, Overview, and Settings screens. They found that the decorative onboarding step dots had an `aria-label` without a role. The dots now expose progress-bar semantics with minimum, maximum, and current step values. The Overview audit also found that the static daily heatmap used grid roles without the required row hierarchy; it now exposes a labeled list, matching its non-interactive behavior. All three focused axe checks pass after these corrections. The jsdom axe checks disable color-contrast because jsdom does not render CSS; the separate palette script checks the configured token combinations instead.

The light-theme accent colors were also too low-contrast for focus indicators. Light mode now uses darker accent variants; `pnpm test:accessibility-colors` checks theme text contrast, accent focus contrast, and accent-button foreground contrast for all four configured accents in dark and light mode. CI runs this check. These automated checks cover only the tested screen and semantic color combinations; they do not establish WCAG AA conformance or screen-reader compatibility across the application.
## Listening chart alternatives — 2026-12-06

The overview yearly activity chart keeps its compact visual form and now provides an expandable semantic table with year, listening time, and play counts. The daily heatmap exposes labeled list items for each date and minute value plus an expandable table with every day, listening time, and play count; this gives the color scale a non-color alternative.

The detailed analytics bars already expose labeled values as list items, and its weekday/hour heatmap exposes labeled grid cells. This change does not constitute a full screen-reader compatibility review or WCAG AA assessment.

## Automated component checks — 2026-12-06

The axe-core jsdom suite now checks the onboarding welcome and Settings surfaces, the Overview, all six Analytics views, the open global-search palette, and the open history-export, reconciliation-preview, and catalog-detail dialogs. The catalog dialog check runs in English and Korean while initial focus is active. Analytics is a named region, and its non-interactive daily calendar uses list/listitem semantics. CSS color contrast is excluded from axe in jsdom because it does not render styles; `pnpm test:accessibility-colors` separately checks declared dark/light theme tokens and muted hero text (9.32:1 in dark mode; 6.70:1 in light mode). These checks do not replace a manual keyboard, screen-reader, zoom, or reflow assessment, and do not establish WCAG AA conformance.

### Narrow viewport check (2026-12-06)

At a 320 CSS-pixel viewport, onboarding initially overflowed because ody imposed a 360px minimum width. The minimum is now 320px with compact onboarding header/content spacing and a responsive welcome heading. A live Edge viewport check measured document/body widths of 320px and visually reviewed the welcome screen; no horizontal overflow remained. This check covers the onboarding welcome screen only, not every route at browser zoom levels.

At a 200% equivalent layout viewport (640 CSS pixels), onboarding measured document/body widths of 640px with no elements extending beyond the viewport. This is a viewport simulation in Edge, not a complete browser zoom review of every route.

A live Edge keyboard pass on the onboarding welcome screen cycled focus through the language control and Get Started button, then returned to the start of the sequence. This check used CDP Tab key events; it does not assess spoken screen-reader output or every onboarding step.

Automated axe coverage also includes the Library History route with its empty state rendered. As elsewhere, jsdom color contrast is excluded and this is not a screen-reader compatibility claim.

### Settings route viewport and keyboard check (2026-12-06)

In Edge, the Settings route was measured at a 320 CSS-pixel viewport: `window.innerWidth`, document width, and body width were all 320px, with no inspected element extending beyond the viewport. A Tab pass reached the eight sidebar route buttons in sequence; each focused button had a computed `outline-style: solid`. This browser preview does not exercise native Tauri dialogs or establish spoken screen-reader output, and it is not a full route-by-route reflow or browser zoom audit.

### Real-browser axe run with color contrast enabled (2026-12-07)

axe-core 4.x (WCAG 2 A/AA and 2.1 AA rules) was run in headless Edge, with CSS applied and color contrast enabled, against the Library shell in dark and light themes. Routes covered: Overview, Tracks, Artists, Albums, Analytics, History, Replay, Data Management, Settings and the Appearance section, using mocked local data at a 1440x900 viewport. Two light-theme contrast failures were found and fixed: the status-bar `Connect Spotify` button (3.59:1, now uses the accent foreground token) and the artist card rank (3.83:1, now uses the primary text color). After the fix, no color-contrast violations remained on these routes. Page-title and `lang` findings came from the test harness page, not the app shell. This run used the default accent only, did not cover Korean, dialogs, hover/focus states or the other accent colors, and does not establish WCAG AA conformance.

### Settings sections axe run and visual check (2026-12-07)

axe-core (WCAG 2 A/AA and 2.1 AA, color contrast enabled) was run in headless Edge against each of the seven Settings sections (General, Appearance, Spotify Connection, Statistics, Live Tracking, Privacy & Storage, About) in dark and light themes with mocked local data at 1440x900, and reported no violations. Screenshots of Spotify Connection, Privacy & Storage and the Korean About section were reviewed; the Spotify Connection text ran its link into the sentence and its two action buttons were spaced as a three-column grid, both fixed. This run used the default accent, English for the axe pass, and did not cover dialogs, hover/focus states, other accents or screen-reader output, so it does not establish WCAG AA conformance.

### Accent color contrast run (2026-12-07)

axe-core color-contrast was run in headless Edge for all four accents (green, blue, purple, orange) in dark and light themes across Overview, Tracks, Artists, Albums, Analytics, History, Replay and Settings with mocked rows at 1440x900. The only failure was the artist card rank in dark blue (3.69:1) and dark purple (4.11:1) on the cover background; the rank now uses the primary text color in every theme, and no color-contrast violations remained. Dialogs, hover and focus states, Korean contrast and screen-reader output were not covered, so this does not establish WCAG AA conformance.

### Korean contrast run (2026-12-07)

axe-core color-contrast was run in headless Edge with the Korean language on the nine Library routes plus Settings, in dark and light themes with the default accent, using mocked rows at 1440x900. No color-contrast violations were reported. This does not cover dialogs, hover and focus states, Korean screen-reader output or conformance beyond the tested scope.

### Search input focus indicator (2026-12-07)

A CSS review found that the top-bar search field and the Global Search dialog input remove the native input outline without a replacement, so keyboard focus was not visible there. Both containers now show a 2px accent outline on `:focus-within`. This was a stylesheet review plus the existing axe runs; real keyboard focus order and visibility across the rest of the app were not re-measured.

### Dialog keyboard behavior review (2026-12-07)

All four dialogs (catalog detail, Global Search, reconciliation preview, export) have `role="dialog"`, `aria-modal="true"` and an accessible name, and use the shared `useDialogFocus` hook, which moves focus into the dialog, traps Tab and Shift+Tab, closes on Escape and returns focus to the previously focused control. This is a code review; spoken screen-reader output and pointer hover states were not tested and remain open on #85.

### Hover state review (2026-12-07)

The stylesheet defines six hover rules. Five only switch to existing theme tokens and keep their contrast. `.primary:hover` used a fixed bright green, which put light text on it in the light theme at about 1.5:1 and ignored the chosen accent. It now brightens the current accent by 5%, which keeps the text above 4.5:1 on all four light theme accents. The ratios come from the token values, not from a rendered hover. Spoken screen-reader output was not tested and remains open on #85.

Measured with a real mouse hover through Edge DevTools (dark and light, `:hover` confirmed active): primary button text on the hovered accent is readable (light theme: white on #007a33 brightened 5%); inactive nav item 15.52:1 dark and 14.84:1 light; Tracks table row text 7.38:1 dark and 6.77:1 light. Of the six hover rules in the stylesheet, the three Global Search ones were not measured; they reuse the same tokens.

### Accessibility tree review (2026-12-07)

Dumped the browser accessibility tree with Edge DevTools `Accessibility.getFullAXTree` for Overview, Tracks, Artists, Albums and Analytics (dark, English, mocked data). No button, link or input had an empty accessible name, and every page had one `main` landmark. It also showed that the sidebar was a generic `aside` and that the current page was only shown by colour. The sidebar is now a `nav` named "Main" and the active item carries `aria-current="page"` (#163). History, Replay, Data Management and Settings were not covered because the harness clicked the wrong items after the Analytics sub-items appeared. This is the structure a screen reader receives, not its spoken output.

Follow-up: the same accessibility tree dump, reloading the page per route, covered History, Replay, Data Management and Settings. No button, link or input had an empty accessible name, each page has a heading, and the sidebar item for the open page carries `aria-current="page"` in the DOM. Replay needed a mocked summary to render. Not covered: spoken output, other languages and themes for this check, and dialogs opened from these pages.
