import { describe, expect, it } from "vitest";
import { fallbackHint } from "./fallback";

describe("fallbackHint", () => {
  it("says how to add an LLM when none answered", () => {
    expect(fallbackHint("extractive (provider unavailable)")).toContain("lumen mock-llm");
  });

  it("points a local only collection at Settings", () => {
    expect(fallbackHint("extractive (llm_policy)")).toContain("Settings");
  });

  it("stays quiet when a model answered", () => {
    expect(fallbackHint("groq/llama-3.3-70b-versatile")).toBeNull();
    expect(fallbackHint(undefined)).toBeNull();
  });
});
