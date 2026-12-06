import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const css = await readFile(new URL("../src/theme.css", import.meta.url), "utf8");
const palettes = {
  dark: { background: "#121212", surface: "#181818", text: "#fff", muted: "#a7a7a7", hero: "#14301f", heroMuted: "#b7d9c2", accents: ["#1ed760", "#3988ff", "#a879ff", "#ff9f43"], foreground: "#092410" },
  light: { background: "#f5f6f7", surface: "#fff", text: "#191b1e", muted: "#555c64", hero: "#e4f4e9", heroMuted: "#385b45", accents: ["#007a33", "#0056b3", "#6f35b5", "#994d00"], foreground: "#fff" },
};

function luminance(hex) {
  const normalized = hex.length === 4 ? `#${[...hex.slice(1)].map(value => value + value).join("")}` : hex;
  const channels = normalized.slice(1).match(/.{2}/g).map(value => parseInt(value, 16) / 255);
  const [r, g, b] = channels.map(value => value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(first, second) {
  const values = [luminance(first), luminance(second)].sort((a, b) => b - a);
  return (values[0] + 0.05) / (values[1] + 0.05);
}

function assertToken(selector, token, value) {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const blocks = [...css.matchAll(new RegExp(`${escaped}\\s*\\{([^}]*)\\}`, "g"))].map(match => match[1]);
  assert.ok(blocks.length, `Missing CSS selector ${selector}`);
  assert.ok(blocks.some(block => new RegExp(`${token}\\s*:\\s*${value.replaceAll("#", "\\#")}\\s*;`, "i").test(block)), `${selector} must define ${token}: ${value}`);
}

for (const [mode, selector] of [["dark", ":root"], ["light", ':root[data-theme="light"]']]) {
  const palette = palettes[mode];
  assertToken(selector, "--app-bg", palette.background);
  assertToken(selector, "--app-surface", palette.surface);
  assertToken(selector, "--app-text", palette.text);
  assertToken(selector, "--app-muted", palette.muted);
  assertToken(selector, "--app-hero", palette.hero);
  assertToken(selector, "--app-hero-muted", palette.heroMuted);
  assertToken(selector, "--app-accent", palette.accents[0]);
  if (mode === "dark") assertToken(selector, "--app-accent-foreground", palette.foreground);
  for (const [accent, color] of ["blue", "purple", "orange"].map((name, index) => [name, palette.accents[index + 1]])) {
    assertToken(`${selector}[data-accent="${accent}"]`, "--app-accent", color);
  }
}

for (const [mode, palette] of Object.entries(palettes)) {
  for (const color of [palette.text, palette.muted]) {
    assert.ok(contrast(color, palette.background) >= 4.5, `${mode}: text token ${color} fails 4.5:1 on background`);
    assert.ok(contrast(color, palette.surface) >= 4.5, `${mode}: text token ${color} fails 4.5:1 on surface`);
  }
  assert.ok(contrast(palette.heroMuted, palette.hero) >= 4.5, `${mode}: hero muted text fails 4.5:1 on hero surface`);
  for (const accent of palette.accents) {
    assert.ok(contrast(accent, palette.background) >= 3, `${mode}: accent ${accent} fails 3:1 focus contrast on background`);
    assert.ok(contrast(accent, palette.surface) >= 3, `${mode}: accent ${accent} fails 3:1 focus contrast on surface`);
    assert.ok(contrast(palette.foreground, accent) >= 4.5, `${mode}: accent foreground fails 4.5:1 on ${accent}`);
  }
}

console.log("Theme text, accent foreground, and focus contrast checks passed.");

