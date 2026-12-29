import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { OtherPrograms } from "./other-programs";

describe("OtherPrograms", () => {
  afterEach(cleanup);

  it("says each program waits for permission and what to use instead", () => {
    render(<OtherPrograms />);
    expect(screen.getAllByText(/Waiting for permission from its maker/)).toHaveLength(3);
    expect(screen.getByText(/ANTHROPIC_API_KEY/)).toBeInTheDocument();
    expect(screen.queryByRole("button")).toBeNull();
  });
});
