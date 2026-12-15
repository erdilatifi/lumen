import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ReviewItem } from "@/api/types";
import { ReviewCard } from "./review-card";

const item: ReviewItem = {
  id: "i1",
  claim: "Rust 1.0 shipped in 2015.",
  sources: [
    { id: "s1", title: "history.md", text: "Rust 1.0 shipped in 2015 with Cargo." },
    { id: "s2", title: null, text: "Ownership moves values." },
  ],
};

describe("ReviewCard", () => {
  afterEach(cleanup);

  it("shows the claim and its sources and nothing the checker said", () => {
    render(<ReviewCard item={item} busy={false} onSubmit={() => {}} />);
    expect(screen.getByText(item.claim)).toBeInTheDocument();
    expect(screen.getByText(/Rust 1.0 shipped in 2015 with Cargo/)).toBeInTheDocument();
    expect(screen.queryByText(/verdict|score|confidence|model/i)).toBeNull();
    expect(screen.getAllByRole("radiogroup").map((g) => g.getAttribute("aria-label"))).toEqual(["Label", "Evidence shown"]);
  });

  it("asks whether the evidence was among the sources and needs both answers", () => {
    const submit = vi.fn();
    render(<ReviewCard item={item} busy={false} onSubmit={submit} />);
    expect(screen.getByText("Was the evidence among the sources shown?")).toBeInTheDocument();
    const save = screen.getByRole("button", { name: "Save label" });
    expect(save).toBeDisabled();
    fireEvent.click(screen.getByRole("radio", { name: "Contradicted" }));
    expect(save).toBeDisabled();
    fireEvent.click(screen.getByRole("radio", { name: "Partly" }));
    expect(save).toBeEnabled();
    fireEvent.click(save);
    expect(submit).toHaveBeenCalledTimes(1);
    const body = submit.mock.calls[0]![0];
    expect(body).toMatchObject({ label: "contradicted", evidence_shown: "partly" });
    expect(body.span).toBeUndefined();
    expect(body.seconds).toBeGreaterThanOrEqual(0);
  });

  it("lists every label", () => {
    render(<ReviewCard item={item} busy onSubmit={() => {}} />);
    for (const name of ["Supported", "Unsupported", "Contradicted", "Unsure", "Yes", "Partly", "No"]) {
      expect(screen.getByRole("radio", { name })).toBeInTheDocument();
    }
    expect(screen.getByRole("button", { name: "Save label" })).toBeDisabled();
  });

  it("switches the source being read", () => {
    render(<ReviewCard item={item} busy={false} onSubmit={() => {}} />);
    fireEvent.change(screen.getByLabelText("Source"), { target: { value: "s2" } });
    expect(screen.getByText(/Ownership moves values/)).toBeInTheDocument();
  });
});
