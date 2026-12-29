import { expect, it } from "vitest";
import type { TraceRecord } from "@/api/types";
import { NOT_CHECKED, type ChatMessage } from "./chat";
import { fileName, toMarkdown } from "./chat-export";

const message = (over: Partial<ChatMessage>): ChatMessage => ({ id: "m", parent_id: null, role: "assistant", status: "done", answer_kind: "checked", parts: [], trace_ids: [], created_at: 0, ...over });
const trace = {
  hits: [{ chunk: { document_id: "d" }, document_uri: "garden.md" }],
  sources: [{ tag: "S1", document_id: "d" }, { tag: "S2", document_id: "d" }],
} as unknown as TraceRecord;

it("writes the chat with its cited sources and what was not checked", () => {
  const text = toMarkdown("Garden", [
    message({ role: "user", answer_kind: null, parts: [{ type: "text", text: "Beans?" }] }),
    message({ parts: [{ type: "text", text: "Warm soil [S1]." }], trace_ids: ["t"] }),
    message({ answer_kind: "model", parts: [{ type: "text", text: "Sun." }] }),
    message({ status: "stopped", answer_kind: null, parts: [{ type: "text", text: "Half" }] }),
  ], { t: trace });
  expect(text).toContain("# Garden\n\n## 1970-01-01 00:00 UTC\n\n**You:** Beans?");
  expect(text).toContain("**Lumen:** Warm soil [S1].\n\n*Checked against your files when it was written*\n\nSources:\n- S1: garden.md");
  expect(text).not.toContain("S2");
  expect(text).toContain(`**Lumen:** Sun.\n\n*${NOT_CHECKED}*`);
  expect(text).toContain("**Lumen:** Half\n\n*This answer was not finished and not checked.*");
});

it("writes which files were not searched", () => {
  const unsearched = { type: "unsearched", collections: ["Old files"] };
  const text = toMarkdown("Garden", [
    message({ parts: [{ type: "text", text: "Warm soil." }, unsearched] }),
    message({ answer_kind: null, parts: [{ type: "text", text: "raw" }, unsearched] }),
  ], {});
  expect(text).toContain("*Checked against your files when it was written*\n\n*Lumen could not search Old files. There may be more about this in there.*");
  expect(text).toContain("**Lumen:** Lumen found no answer, but it could not search Old files. The answer may be there.\n");
  expect(text).not.toContain("raw");
});

it("writes where a source comes from and which files disagree", () => {
  const said = (name: string, text: string) => ({ document_id: name, name, date: { kind: "changed" as const, at: 0 }, text });
  const origins = trace.sources.map((s) => ({ ...said("garden.md", ""), document_id: s.document_id, owner: "others" as const }));
  const provenance = { origins, disagreements: [{ first: said("garden.md", "Warm soil."), second: said("notes.md", "Cold soil.") }] };
  const text = toMarkdown("Garden", [message({ parts: [{ type: "text", text: "Warm soil [S1]." }, { type: "provenance", provenance }], trace_ids: ["t"] })], { t: trace });
  expect(text).toContain('Two files disagree.\n- garden.md (changed 1970-01-01): "Warm soil."\n- notes.md (changed 1970-01-01): "Cold soil."');
  expect(text).toContain("- S1: garden.md (changed 1970-01-01, from others)");
});

it("names the file after the chat with safe characters", () => {
  expect(fileName("Beete / März: Plan?")).toBe("Beete-März-Plan.md");
  expect(fileName("../..")).toBe("chat.md");
});

it("loads and links nothing, whatever the answer says", () => {
  const evil = "https://evil.example/p.png";
  const words = [`![x](${evil})`, `![S1]`, `[S1]: ${evil}`, `[here](${evil})`, `<img src="${evil}">`, `\\<img src="${evil}">`, `\\\\<img src="${evil}">`, `<${evil}>`];
  for (const hostile of words) {
    const said = { document_id: "d", name: hostile, date: { kind: "changed" as const, at: 0 }, text: hostile };
    const provenance = { origins: [], disagreements: [{ first: said, second: said }], only_from_others: [hostile] };
    const text = toMarkdown(hostile, [message({ parts: [{ type: "text", text: hostile }, { type: "provenance", provenance }, { type: "unsearched", collections: [hostile] }] })], {});
    expect(text).not.toMatch(/!\[|\][(:]|(?<!\\)(\\\\)*<(?=[a-z])/i);
  }
});

it("keeps code as it is, in a fence that the code cannot close", () => {
  const code = "    ```\none\n\n![x](https://evil.example)\n    ```";
  expect(toMarkdown("T", [message({ parts: [{ type: "text", text: code }] })], {})).toContain("**Lumen:**\n\n```\none\n\n![x](https://evil.example)\n```\n");
  const nested = "```md\n````\n[a](b)\n```";
  expect(toMarkdown("T", [message({ parts: [{ type: "text", text: nested }] })], {})).toContain("`````md\n````\n[a](b)\n`````");
});

it("says when the sources of an answer could not be read", () => {
  const cited = message({ parts: [{ type: "text", text: "Warm soil [S1]." }], trace_ids: ["t"] });
  expect(toMarkdown("T", [cited], { t: undefined })).toContain("*The sources of this answer could not be read, so they are missing here.*");
  expect(toMarkdown("T", [cited], { t: trace })).not.toContain("could not be read");
});
