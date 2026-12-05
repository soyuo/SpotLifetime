import { useState } from "react";
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { useDialogFocus } from "./useDialogFocus";

function DialogHarness({ dismissOnEscape = true }: { dismissOnEscape?: boolean }) {
  const [open, setOpen] = useState(false);
  const dialogRef = useDialogFocus<HTMLElement>(() => setOpen(false), open, dismissOnEscape);

  return <>
    <button type="button" onClick={() => setOpen(true)}>Open dialog</button>
    {open && <section ref={dialogRef} tabIndex={-1} role="dialog" aria-modal="true" aria-label="Example dialog">
      <button type="button">First action</button>
      <button type="button">Last action</button>
    </section>}
  </>;
}

describe("useDialogFocus", () => {
  it("focuses the dialog, traps both Tab directions, closes on Escape, and restores focus", () => {
    render(<DialogHarness />);
    const opener = screen.getByRole("button", { name: "Open dialog" });
    opener.focus();
    fireEvent.click(opener);

    const first = screen.getByRole("button", { name: "First action" });
    const last = screen.getByRole("button", { name: "Last action" });
    expect(document.activeElement).toBe(first);

    fireEvent.keyDown(first, { key: "Tab", shiftKey: true });
    expect(document.activeElement).toBe(last);
    fireEvent.keyDown(last, { key: "Tab" });
    expect(document.activeElement).toBe(first);

    fireEvent.keyDown(first, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
  });

  it("keeps a non-dismissible dialog open on Escape", () => {
    const onEscape = vi.fn();
    function NonDismissibleHarness() {
      const dialogRef = useDialogFocus<HTMLElement>(onEscape, true, false);
      return <section ref={dialogRef} tabIndex={-1} role="dialog" aria-modal="true" aria-label="Confirm action">
        <button type="button">Confirm</button>
      </section>;
    }

    render(<NonDismissibleHarness />);
    fireEvent.keyDown(screen.getByRole("button", { name: "Confirm" }), { key: "Escape" });
    expect(screen.getByRole("dialog", { name: "Confirm action" })).not.toBeNull();
    expect(onEscape).not.toHaveBeenCalled();
  });
});
