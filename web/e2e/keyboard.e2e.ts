import { expect, test, type Locator, type Page } from "@playwright/test";
import { startLocalServer } from "./local-server";

const notes = { id: "c-notes", name: "notes", llm_policy: "local_only", document_count: 1, default_index_id: null, created_at: 1 };
const garden = { id: "p1", name: "Garden", goal: "", instructions: "", llm_policy: "local_only", status: "active", created_at: 1, updated_at: 1 };
const sentence = "Beans grow best in warm soil [S1].";
const source = { tag: "S1", document_id: "d1", text: "Beans grow best in warm soil.", score: 0.9, tokens: 8, start: 0, end: 29, chunk_ids: [] };
const events = [
  { type: "retrieval", trace_id: "t1", query: "What grows here?", index_id: "i", hits: [], sources: [source], signals: {}, timings: {} },
  { type: "token", text: sentence },
  { type: "claim_check", sentence_index: 0, sentence, start: 0, end: sentence.length, cited: ["S1"], verdict: "supported", score: 0.9, evidence: [], unmatched: [] },
  { type: "done", trace_id: "t1", answer: sentence, verified_answer: sentence, status: "verified", abstained: false, confidence: 0.9, coverage: null, generator: "mock", timings: { total_ms: 1 } },
];
const trace = { id: "t1", query: "What grows here?", kind: "answer", origin: "api", created_at: 1, abstained: false, abstain: null, confidence: 0.9, coverage: null, top_score: 0.9, generator: "mock", answer: sentence, hits: [], sources: [source], claims: [], timings: { total_ms: 1 } };

let local: Awaited<ReturnType<typeof startLocalServer>>;

test.beforeEach(async () => {
  const folders: unknown[] = [];
  local = await startLocalServer(({ method, path }) => {
    if (path === "/v1/collections") return { json: [notes] };
    if (path === "/v1/projects") return { json: [garden] };
    if (path === "/v1/projects/p1") return { json: garden };
    if (path === "/v1/projects/p1/collections") return { json: { collections: [], hidden: 0 } };
    if (path === "/v1/conversations") return { json: [] };
    if (path === "/v1/sources/estimate") return { json: { location: "/home/ana/seeds", files: 2, bytes: 2000, seconds: 5, left_out: [] } };
    if (path === "/v1/sources") {
      if (method === "GET") return { json: folders };
      const folder = { id: "s1", collection_id: notes.id, name: "seeds", location: "/home/ana/seeds", state: "ready", counts: { ok: 2, partial: 0, skipped: 0, failed: 0 }, last_sync_at: 1 };
      folders.push(folder);
      return { status: 201, json: folder };
    }
    if (path === "/v1/query") return { text: events.map((event) => `data: ${JSON.stringify(event)}\n\n`).join("") };
    if (path === "/v1/traces/t1") return { json: trace };
    return undefined;
  });
});
test.afterEach(() => local.stop());

async function tabTo(page: Page, target: Locator) {
  await expect(target).toBeVisible();
  for (let pressed = 0; pressed < 80; pressed++) {
    if (await target.evaluate((element) => element === document.activeElement)) return;
    await page.keyboard.press("Tab");
  }
  throw new Error(`Tab never reached ${target}`);
}

async function press(page: Page, target: Locator) {
  await tabTo(page, target);
  await page.keyboard.press("Enter");
}

test("the main journey works with keys alone", async ({ page }) => {
  await page.goto(local.url);
  await press(page, page.getByRole("link", { name: "Projects" }));
  await press(page, page.getByRole("link", { name: /Garden/ }));
  await expect(page.getByRole("heading", { name: "Garden", level: 1 })).toBeVisible();

  await press(page, page.getByRole("link", { name: "Knowledge" }));
  await tabTo(page, page.getByRole("textbox", { name: "Folder to add" }));
  await page.keyboard.type("/home/ana/seeds");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Start reading" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByText("up to date")).toBeVisible();

  await press(page, page.getByRole("link", { name: "Ask", exact: true }));
  await tabTo(page, page.getByRole("textbox", { name: "Question" }));
  await page.keyboard.type("What grows here?");
  await page.keyboard.press("Enter");

  const cite = page.getByRole("button", { name: "Show source S1" });
  await press(page, cite);
  await expect(cite).toHaveAttribute("aria-pressed", "true");
  await page.keyboard.press("Escape");
  await expect(cite).toHaveAttribute("aria-pressed", "false");
  await expect(cite).toBeFocused();

  const details = page.getByRole("button", { name: "Details", exact: true });
  await press(page, details);
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(details).toBeFocused();
});
