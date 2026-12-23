import { describe, expect, it } from "vitest";
import { fallbackHint, hintParts } from "./fallback";

describe("fallbackHint", () => {
  it("says how to add an LLM when none answered", () => {
    expect(fallbackHint("extractive (provider unavailable)")).toContain("local model server");
  });

  it("points a local only collection at Settings", () => {
    expect(fallbackHint("extractive (llm_policy)")).toContain("Settings");
  });

  it("says a no LLM answer quotes the sources", () => {
    expect(fallbackHint("extractive (no_llm)")).toContain("No AI model may write answers");
    expect(fallbackHint("extractive (llm_policy)")).not.toContain("LLM");
  });

  it("stays quiet when a model answered", () => {
    expect(fallbackHint("groq/llama-3.3-70b-versatile")).toBeNull();
    expect(fallbackHint(undefined)).toBeNull();
  });

  it("marks commands so they never break across lines", () => {
    const parts = hintParts("Run lumen mock-llm, or edit .env (see .env.example).");
    expect(parts.filter((p) => p.code).map((p) => p.text)).toEqual(["lumen mock-llm", ".env", ".env.example"]);
    expect(parts.map((p) => p.text).join("")).toBe("Run lumen mock-llm, or edit .env (see .env.example).");
  });
});
