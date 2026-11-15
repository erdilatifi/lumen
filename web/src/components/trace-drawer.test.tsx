import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import recorded from "../../public/replay/traces/01a1d971b76b77a0928391954c4f0f31.json";
import type { TraceRecord } from "@/api/types";
import { TraceBody } from "./trace-drawer";

describe("TraceBody", () => {
  it("names the tokens a claim could not find in its evidence", () => {
    const trace = recorded as unknown as TraceRecord;
    const claims = trace.claims.map((c, i) => (i === 0 ? { ...c, unmatched: ["u64", "Rayon"] } : c));
    render(<TraceBody trace={{ ...trace, claims }} />);
    expect(screen.getAllByText(/Not in the evidence/)).toHaveLength(1);
    expect(screen.getByText("u64")).toBeInTheDocument();
    expect(screen.getByText("Rayon")).toBeInTheDocument();
  });
});
