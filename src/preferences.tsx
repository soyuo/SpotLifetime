import { createContext, useContext } from "react";

export type TimeFormat = "12h" | "24h";
export type ListeningUnit = "minutes" | "hours" | "days";
export type DisplayPreferences = { timeFormat: TimeFormat; listeningUnit: ListeningUnit; setPreference: (key: "time-format" | "listening-unit", value: string) => void };

export const PreferencesContext = createContext<DisplayPreferences>({ timeFormat: "24h", listeningUnit: "minutes", setPreference: () => {} });

export function usePreferences() {
  return useContext(PreferencesContext);
}

const unitMs = { minutes: 60_000, hours: 3_600_000, days: 86_400_000 };
const unitLabel = { minutes: "min", hours: "hr", days: "days" };

export function formatListening(ms: number, unit: ListeningUnit) {
  const value = ms / unitMs[unit];
  return `${value.toLocaleString(undefined, { maximumFractionDigits: unit === "minutes" ? 0 : 1 })} ${unitLabel[unit]}`;
}

export function formatDateTime(value: string, timeFormat: TimeFormat) {
  return new Date(value).toLocaleString(undefined, { dateStyle: "short", timeStyle: "short", hour12: timeFormat === "12h" });
}
