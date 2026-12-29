import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { OtherPrograms } from "./other-programs";

describe("OtherPrograms", () => {
  afterEach(cleanup);

  it("says each program is off until its maker gives permission, and nothing more", () => {
    render(<OtherPrograms />);
    expect(screen.getAllByText("Off until its maker gives permission")).toHaveLength(3);
    expect(screen.queryByText(/API key/)).toBeNull();
    expect(screen.queryByRole("button")).toBeNull();
  });
});
