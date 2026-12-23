import { describe, expect, it } from "vitest";
import { fallbackHint, hintParts } from "./fallback";

const unanswered = "extractive (provider unavailable)";

describe("fallbackHint", () => {
  it("says in plain words what to do when no model answered", () => {
    const hint = fallbackHint(unanswered, false);
    expect(hint).toContain("Settings");
    expect(hint).not.toMatch(/\bllm\b|\.env|lumen serve|hosted|provider/i);
  });

  it("names the commands with Developer tools on", () => {
    expect(fallbackHint(unanswered, true)).toContain("lumen serve");
    expect(fallbackHint(unanswered, true)).not.toContain("LLM");
  });

  it("points a local only collection at Settings", () => {
    expect(fallbackHint("extractive (llm_policy)", false)).toContain("Settings");
  });

  it("says a no LLM answer quotes the sources", () => {
    expect(fallbackHint("extractive (no_llm)", false)).toContain("No AI model may write answers");
    expect(fallbackHint("extractive (llm_policy)", false)).not.toContain("LLM");
  });

  it("stays quiet when a model answered", () => {
    expect(fallbackHint("groq/llama-3.3-70b-versatile", false)).toBeNull();
    expect(fallbackHint(undefined, false)).toBeNull();
  });

  it("marks commands so they never break across lines", () => {
    const parts = hintParts("Run lumen serve, or edit .env (see .env.example).");
    expect(parts.filter((p) => p.code).map((p) => p.text)).toEqual(["lumen serve", ".env", ".env.example"]);
    expect(parts.map((p) => p.text).join("")).toBe("Run lumen serve, or edit .env (see .env.example).");
  });
});
