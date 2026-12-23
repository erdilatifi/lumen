import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { GoBackCard } from "./go-back-card";

const earlier = { version: "1.0.0", saved: 1_700_000_000, goBack: "tauri://localhost/go-back" };

describe("GoBackCard", () => {
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
  });

  it("is not shown without an earlier version, as in a browser", () => {
    render(<GoBackCard />);
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("says what is not in the copy and leaves the questions to the window", () => {
    vi.stubGlobal("lumenEarlierVersion", earlier);
    const open = vi.fn();
    render(<GoBackCard open={open} />);
    expect(screen.getByText("Go back to Lumen 1.0.0")).toBeInTheDocument();
    expect(screen.getByText(/What you did since then is not in that copy/)).toBeInTheDocument();
    expect(open).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Go back" }));
    expect(open).toHaveBeenCalledExactlyOnceWith(earlier.goBack);
  });
});
