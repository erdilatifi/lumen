import { describe, expect, it } from "vitest";
import { isPicture, placeFor, problemsWith, reading, unread } from "./use-attachments";

describe("files added to a chat", () => {
  const linked = (id: string, access: "read" | "write") => ({ collection: { id }, display_name: id, access }) as never;

  it("go only where the project may write", () => {
    expect(placeFor([linked("r", "read"), linked("w", "write"), linked("x", "write")], "x")).toMatchObject({ display_name: "x" });
    expect(placeFor([linked("r", "read"), linked("w", "write")], "r")).toMatchObject({ display_name: "w" });
    expect(placeFor([linked("r", "read")], "r")).toBeUndefined();
  });

  it("count as read once the server says so", () => {
    expect(reading([{ status: "succeeded" }, { status: "running" }])).toBe(true);
    expect(unread([{ status: "succeeded" }, { status: "queued" }])).toBe(false);
    expect(unread([{ status: "succeeded" }, { status: "failed" }])).toBe(true);
  });

  it("are refused with a reason", () => {
    expect(isPicture({ name: "A.PNG" })).toBe(true);
    expect(isPicture({ name: "notes.md", type: "text/markdown" })).toBe(false);
    expect(problemsWith({ pictures: 1, unsupported: 0, tooLarge: 0 })).toEqual(["Pictures cannot be added yet."]);
  });
});
