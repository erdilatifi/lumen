import { readFile } from "node:fs/promises";
import { expect, test, type Page } from "@playwright/test";
import { startLocalServer } from "./local-server";

const QUESTION = "How long do refunds take?";
const WRITTEN = Date.UTC(2026, 2, 3, 12);
const WORDS = ["Refunds take a month.", "Parcels are free.", "Shops open at nine."];
const place = (text: string, now: string | null) => ({
  document_id: "d1",
  uri: "file:///terms.md",
  title: "terms.md",
  role: "support",
  revision: 1,
  start: 0,
  end: 21,
  text,
  current: now && { revision: 2, start: 0, end: 20, text: now },
});
const SENTENCES = [
  { sentence_index: 0, sentence: WORDS[0], state: "dirty", reason: "place_changed", since: WRITTEN, places: [place("Refunds take a month.", "Refunds take a week.")] },
  { sentence_index: 1, sentence: WORDS[1], state: "withdrawn", reason: "place_vanished", since: WRITTEN, places: [place("Parcels are free.", null)] },
  { sentence_index: 2, sentence: WORDS[2], state: "live", reason: "checked", since: WRITTEN, places: [] },
];

let local: Awaited<ReturnType<typeof startLocalServer>>;

test.beforeEach(async () => {
  const recorded = JSON.parse(await readFile("public/replay/traces/01a1d971b76b77a0928391954c4f0f31.json", "utf8"));
  const claims = WORDS.map((sentence, i) => ({ ...recorded.claims[0], sentence_index: i, sentence, verdict: "supported" }));
  const trace = { ...recorded, id: "t1", kind: "answer", collection_id: "notes", query: QUESTION, abstained: false, created_at: WRITTEN, claims, claim_rows: [], feedback: [] };
  const answers: Record<string, unknown> = {
    "/v1/collections": [{ id: "notes", name: "notes", llm_policy: "local_only", document_count: 1, default_index_id: null, created_at: 1, read_groups: [] }],
    "/v1/traces": [trace],
    "/v1/traces/t1": trace,
    "/v1/answers/changed": [{ answer_id: "t1", collection_id: "notes", question: QUESTION, answered_at: WRITTEN, changed_at: WRITTEN + 60_000, sentences: ["dirty", "withdrawn"] }],
    "/v1/answers/t1/lineage": { answer_id: "t1", in_chat: false, sentences: SENTENCES },
  };
  local = await startLocalServer(({ path }) => (path in answers ? { json: answers[path] } : undefined));
});
test.afterEach(() => local.stop());

const fits = (page: Page) =>
  page.evaluate(() => [...document.querySelectorAll("main *, [role=dialog] *")].filter((e) => e.checkVisibility() && e.getBoundingClientRect().right > window.innerWidth + 1).length === 0);

for (const { name, width, height, theme } of [
  { name: "a wide dark window", width: 1280, height: 800, theme: "dark" },
  { name: "a phone in light colours", width: 375, height: 812, theme: "light" },
])
  test(`a changed answer is opened and closed with the keyboard in ${name}`, async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await page.setViewportSize({ width, height });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.goto(`${local.url}/activity`);
    if (theme === "dark") await page.getByRole("button", { name: "Switch to dark theme" }).click();
    await expect(page.getByRole("button", { name: theme === "dark" ? "Switch to light theme" : "Switch to dark theme" })).toBeVisible();

    const row = page.getByRole("list", { name: "Changed answers" }).getByRole("button");
    await expect(row).toContainText("1 to be checked again");
    await expect(row).toContainText("1 no longer supported");
    expect(await fits(page)).toBe(true);
    if (process.env.SHOTS_DIR) await page.screenshot({ path: `${process.env.SHOTS_DIR}/activity-${width}.png` });

    await row.focus();
    await page.keyboard.press("Enter");
    const changed = page.getByRole("dialog").getByRole("region", { name: "Changed sources" });
    await expect(changed).toContainText("Refunds take a week.");
    await expect(changed).toContainText("This passage is no longer there.");
    await expect(changed.getByRole("button", { name: "Update this answer" })).toBeVisible();
    expect(await fits(page)).toBe(true);
    if (process.env.SHOTS_DIR) await page.screenshot({ path: `${process.env.SHOTS_DIR}/changed-${width}.png` });

    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toBeHidden();
    await expect(row).toBeFocused();

    await page.keyboard.press("Enter");
    await changed.getByRole("button", { name: "Update this answer" }).press("Enter");
    await expect(page.getByRole("dialog")).toBeHidden();
    await expect(page.getByRole("textbox", { name: "Question" })).toBeFocused();
    expect(errors).toEqual([]);
  });
