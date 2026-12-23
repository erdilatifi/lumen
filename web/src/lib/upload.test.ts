import { describe, expect, it } from "vitest";
import { MAX_BATCH_BYTES, MAX_FILE_BYTES, MAX_BINARY_BYTES, jobSummary, planUpload, toBase64 } from "./upload";

describe("planUpload", () => {
  it("keeps supported text files and counts the rest", () => {
    const plan = planUpload([
      { name: "guide/intro.md", size: 10 },
      { name: "src/lib.rs", size: 10 },
      { name: "report.pdf", size: 10 },
      { name: "slides.key", size: 10 },
      { name: "node_modules/x/readme.md", size: 10 },
      { name: "Makefile", size: 10 },
      { name: "big.txt", size: MAX_FILE_BYTES + 1 },
    ]);
    expect(plan.batches.map((b) => b.map((f) => f.name))).toEqual([["guide/intro.md", "src/lib.rs", "report.pdf"]]);
    expect(plan.unsupported).toBe(3);
    expect(plan.tooLarge).toBe(1);
  });

  it("splits batches under the request size limit", () => {
    const size = MAX_FILE_BYTES - 1;
    const files = Array.from({ length: Math.ceil(MAX_BATCH_BYTES / size) + 1 }, (_, i) => ({ name: `${i}.md`, size }));
    const plan = planUpload(files);
    expect(plan.batches.length).toBe(2);
    expect(plan.batches.flat().length).toBe(files.length);
  });
});

describe("PDF and Word uploads", () => {
  it("allows larger PDF and Word files and counts their base64 size against the batch", () => {
    const plan = planUpload([
      { name: "book.pdf", size: 20 * 1024 * 1024 },
      { name: "manual.PDF", size: 20 * 1024 * 1024 },
      { name: "notes.docx", size: 20 * 1024 * 1024 },
      { name: "huge.pdf", size: MAX_BINARY_BYTES + 1 },
    ]);
    expect(plan.batches.map((b) => b.map((f) => f.name))).toEqual([["book.pdf"], ["manual.PDF"], ["notes.docx"]]);
    expect(plan.tooLarge).toBe(1);
  });

  it("encodes bytes as base64", () => {
    expect(toBase64(new TextEncoder().encode("%PDF-1.4").buffer as ArrayBuffer)).toBe("JVBERi0xLjQ=");
  });
});

describe("jobSummary", () => {
  it("turns an ingest report into a sentence and leaves other messages alone", () => {
    const report = JSON.stringify({ documents: 3, inserted: 1, updated: 1, unchanged: 1, chunks: 1200, elapsed_ms: 2500 });
    expect(jobSummary(report)).toBe("3 docs · 2 new or changed · 1 unchanged · 1,200 chunks · 2.5 s");
    expect(jobSummary("loading sources")).toBe("loading sources");
    expect(jobSummary(null)).toBe("");
    expect(jobSummary(JSON.stringify({ documents: 1, inserted: 1, updated: 0, unchanged: 0, chunks: 4, elapsed_ms: 100 }), false)).toBe("1 doc · 1 new or changed · 0 unchanged · 0.1 s");
  });
});
