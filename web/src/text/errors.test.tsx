import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { ErrorNote } from "@/components/ui/misc";
import { plainError } from "@/text/errors";

describe("errors in plain words", () => {
  afterEach(cleanup);

  it("says what to do when Lumen does not answer", () => {
    render(<ErrorNote error={new TypeError("Failed to fetch")} />);
    expect(screen.getByRole("alert").textContent).toBe("Lumen is not answering. Check that it is still running, then try again.");
  });

  it("drops the internal source of a message and keeps the message", () => {
    render(<ErrorNote error={new Error("storage: the disk is full")} />);
    expect(screen.getByRole("alert").textContent).toBe("The disk is full");
  });

  it("does not show a bare status", () => {
    expect([plainError(new Error("HTTP 500")), plainError(new Error("Internal Server Error"))]).toEqual(Array(2).fill("Something went wrong inside Lumen. Try again."));
  });
});
