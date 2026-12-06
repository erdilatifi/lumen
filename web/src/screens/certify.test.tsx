import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Assignment, Labels } from "@/api/types";
import { firstOpen } from "@/lib/certify";
import { Labeller } from "./certify";

vi.mock("@tanstack/react-router", () => ({ useNavigate: () => vi.fn(), useSearch: () => ({}) }));
vi.mock("@/api/backend-context", () => ({ backend: () => ({ mode: "live" }) }));

const item = (id: string, sentences: string[]) => ({ id, question: `question ${id}`, passages: [`passage ${id}`], sentences });
const assignment = (labels: Labels["items"] = {}): Assignment => ({
  items: [item("a", ["One.", "Two.", "Three."]), item("b", ["Four."])],
  labels: { format: "lumen-certify-labels/1", reviewer: "ana", items: labels },
});
const press = async (key: string) => {
  await act(async () => {
    fireEvent.keyDown(window, { key });
  });
};

afterEach(cleanup);

describe("Labeller", () => {
  it("starts at the first item without a label", () => {
    expect(firstOpen(assignment())).toBe(0);
    expect(firstOpen(assignment({ a: { flagged: [], seconds: 1 } }))).toBe(1);
    expect(firstOpen(assignment({ a: { flagged: [], seconds: 1 }, b: { flagged: [], seconds: 1 } }))).toBe(2);
  });

  it("flags with the keyboard and saves the whole label file on n", async () => {
    const save = vi.fn<(labels: Labels) => Promise<void>>().mockResolvedValue(undefined);
    render(<Labeller assignment={assignment()} save={save} />);
    expect(screen.getByText("question a")).toBeInTheDocument();
    await press("j");
    await press("j");
    await press("f");
    await press("k");
    await press("f");
    await press("f");
    expect(screen.getByText("Three.").closest("li")).toHaveAttribute("data-flagged", "true");
    expect(screen.getByText("Two.").closest("li")).not.toHaveAttribute("data-flagged");
    await press("n");
    expect(save).toHaveBeenCalledTimes(1);
    const sent = save.mock.calls[0]?.[0];
    expect(sent?.reviewer).toBe("ana");
    expect(sent?.items.a?.flagged).toEqual([2]);
    expect(sent?.items.a?.seconds).toBeGreaterThanOrEqual(0);
    expect(screen.getByText("question b")).toBeInTheDocument();
    expect(screen.getByTestId("done")).toHaveTextContent("1");
    expect(screen.getByTestId("left")).toHaveTextContent("1");
  });

  it("goes back with p and shows the saved flags", async () => {
    const save = vi.fn<(labels: Labels) => Promise<void>>().mockResolvedValue(undefined);
    render(<Labeller assignment={assignment({ a: { flagged: [1], seconds: 3 } })} save={save} />);
    expect(screen.getByText("question b")).toBeInTheDocument();
    await press("p");
    expect(screen.getByText("question a")).toBeInTheDocument();
    expect(screen.getByText("Two.").closest("li")).toHaveAttribute("data-flagged", "true");
  });

  it("stays on the item and shows the error when saving fails", async () => {
    const save = vi.fn<(labels: Labels) => Promise<void>>().mockRejectedValue(new Error("disk full"));
    render(<Labeller assignment={assignment()} save={save} />);
    await press("Enter");
    expect(screen.getByText("question a")).toBeInTheDocument();
    expect(screen.getByText(/disk full/)).toBeInTheDocument();
    expect(screen.getByTestId("done")).toHaveTextContent("0");
  });

  it("toggles the key list with ?", async () => {
    render(<Labeller assignment={assignment()} save={vi.fn()} />);
    expect(screen.queryByLabelText("Keys")).toBeNull();
    await press("?");
    expect(screen.getByLabelText("Keys")).toBeInTheDocument();
  });
});
