import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import axe from "axe-core";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LanguageContext } from "./i18n";
import { NotificationCenter } from "./NotificationCenter";

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: invokeMock, isTauri: () => true }));

describe("notification center", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "get_notifications") return [{ id: "n1", profileId: "p1", category: "import", title: "Import complete", message: "Imported 2 records", relatedRoute: "history", createdAt: "2026-12-06T00:00:00Z", readAt: null }];
      if (command === "get_unread_notification_count") return 1;
      return undefined;
    });
  });
  afterEach(cleanup);

  it("loads profile notifications and exposes read, delete, and navigation actions", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const onNavigate = vi.fn();
    render(<QueryClientProvider client={client}><LanguageContext.Provider value={{ language: "en", changeLanguage: vi.fn() }}><NotificationCenter profileId="p1" onNavigate={onNavigate} /></LanguageContext.Provider></QueryClientProvider>);

    fireEvent.click(screen.getByRole("button", { name: /Notifications/ }));
    expect(await screen.findByText("Imported 2 records")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Open" }));
    expect(onNavigate).toHaveBeenCalledWith("history");
    fireEvent.click(screen.getByRole("button", { name: /Notifications/ }));
    expect(await screen.findByText("Imported 2 records")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Mark read/ }));
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("mark_notification_read", { profileId: "p1", notificationId: "n1" }));
    fireEvent.click(screen.getByRole("button", { name: "Delete: Import complete" }));
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("delete_notifications", { profileId: "p1", notificationId: "n1" }));
  });

  it("has no automated axe violations in the open notification center", async () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<QueryClientProvider client={client}><LanguageContext.Provider value={{ language: "en", changeLanguage: vi.fn() }}><NotificationCenter profileId="p1" onNavigate={vi.fn()} /></LanguageContext.Provider></QueryClientProvider>);
    fireEvent.click(screen.getByRole("button", { name: /Notifications/ }));
    await screen.findByText("Imported 2 records");
    expect(screen.getByRole("status").textContent).toBe("1 unread notifications");
    const results = await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(results.violations).toEqual([]);
  });

  it("announces notification action failures", async () => {
    invokeMock.mockImplementation(async (command: string) => {
      if (command === "get_notifications") return [];
      if (command === "get_unread_notification_count") return 0;
      if (command === "mark_notification_read") throw new Error("database unavailable");
      return undefined;
    });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<QueryClientProvider client={client}><LanguageContext.Provider value={{ language: "en", changeLanguage: vi.fn() }}><NotificationCenter profileId="p1" onNavigate={vi.fn()} /></LanguageContext.Provider></QueryClientProvider>);
    fireEvent.click(screen.getByRole("button", { name: "Notifications" }));
    fireEvent.click(screen.getByRole("button", { name: "Mark all read" }));
    expect((await screen.findByRole("alert")).textContent).toBe("Could not update notifications");
  });
});
