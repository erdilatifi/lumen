import { expect, test as base, type Page } from "@playwright/test";
import { startLocalServer } from "./local-server";

const notes = { id: "c-notes", name: "notes", llm_policy: "local_only", document_count: 2, default_index_id: null, created_at: 1 };
const other = { ...notes, id: "c-other", name: "other" };
const garden = { id: "p1", name: "Garden", goal: "", instructions: "", llm_policy: "local_only", status: "active", created_at: 1, updated_at: 1 };
const markup = '<img src=x onerror="window.hacked = true"><b>Beans</b> grow best in warm soil';
const file = { document_id: "d2", collection_id: notes.id, collection_name: notes.name, name: "beds.md", text: markup, by_word: true };
const chat = { id: "t1", project_id: garden.id, project_name: garden.name, title: "Spring", text: "When do I plant beans?", updated_at: 1 };
const result = { ...chat, id: "r1", title: "Shopping", text: "Buy beans", kind: "document" };
const none = { files: [], conversations: [], results: [], words_only: [], not_searched: [] };

const test = base.extend<{ app: { url: string; asked: string[] } }>({
  app: async ({ page }, provide) => {
    const asked: string[] = [];
    const documents = ["shed.md", "beds.md"].map((uri, i) => ({ id: `d${i + 1}`, uri, title: uri, char_len: 10, revision: 1 }));
    const local = await startLocalServer(({ path, query }) => {
      if (path === "/v1/search") {
        const q = query.get("q")!;
        asked.push(`${q}@${query.get("project_id") ?? "all"}`);
        if (q === "broken") return { status: 500, json: { title: "Internal Server Error", detail: "the disk is full" } };
        return { json: q.startsWith("bean") ? { ...none, files: [file], conversations: [chat], results: query.has("project_id") ? [] : [result] } : none };
      }
      if (path === "/v1/collections") return { json: [other, notes] };
      if (path.endsWith("/documents")) return { json: path.includes(notes.id) ? documents : [] };
      if (path.startsWith("/v1/documents/")) return { json: { document: documents[1], text: "Beans grow best in warm soil.", chunks: [] } };
      if (path === "/v1/projects") return { json: [garden] };
      if (path === `/v1/projects/${garden.id}`) return { json: garden };
      if (path === `/v1/projects/${garden.id}/collections`) return { json: { collections: [], hidden: 0 } };
      if (["/v1/conversations", "/v1/traces"].includes(path) || path.endsWith("/indexes")) return { json: [] };
      return undefined;
    });
    const problems: string[] = [];
    page.on("pageerror", (e) => problems.push(e.message));
    page.on("console", (m) => ["error", "warning"].includes(m.type()) && !m.text().startsWith("Failed to load resource") && problems.push(m.text()));
    await provide({ url: local.url, asked });
    await local.stop();
    expect(problems).toEqual([]);
  },
});

const box = (page: Page) => page.getByRole("combobox", { name: "Command palette" });

async function look(page: Page, text: string) {
  await page.keyboard.press("Control+k");
  await expect(box(page)).toBeFocused();
  await page.keyboard.type(text);
}

test("the keyboard alone finds a file and opens it", async ({ page, app }) => {
  await page.goto(app.url);
  await page.getByRole("navigation", { name: "Screens" }).waitFor();
  await look(page, "beans");
  await expect(page.getByRole("status")).toHaveText("3 found");
  await expect(page.getByRole("option")).toHaveText([/beds\.md/, /Spring/, /Shopping/]);
  await expect(page.getByRole("option").first()).toContainText(markup);
  expect(await page.evaluate(() => "hacked" in window)).toBe(false);
  expect(app.asked).toEqual(["beans@all"]);
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("option").first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\/corpus\?document=d2$/);
  await expect(page.getByText("Beans grow best in warm soil.")).toBeVisible();
  await look(page, "");
  await expect(box(page)).toHaveValue("");
  await expect(page.getByRole("status")).toHaveCount(0);
});

test("a search can stay in the open project, and a conversation leads to its project", async ({ page, app }) => {
  await page.goto(app.url);
  await page.getByRole("navigation", { name: "Screens" }).waitFor();
  await look(page, "beans");
  await expect(page.getByRole("checkbox")).toHaveCount(0);
  await page.getByRole("option", { name: /Spring/ }).click();
  await expect(page).toHaveURL(/\/projects\/p1$/);
  await expect(page.getByRole("button", { name: "Archive project" })).toBeVisible();
  await look(page, "beans");
  await expect(page.getByRole("status")).toHaveText("3 found");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("checkbox", { name: "Search only in this project" })).toBeFocused();
  await page.keyboard.press("Space");
  await expect(page.getByRole("status")).toHaveText("2 found");
  expect(app.asked.at(-1)).toBe("beans@p1");
});

test("nothing found and a broken search are said plainly", async ({ page, app }) => {
  await page.goto(app.url);
  await page.getByRole("navigation", { name: "Screens" }).waitFor();
  await look(page, "zebra");
  await expect(page.getByRole("status")).toHaveText("Nothing found in your files, conversations and results.");
  await box(page).fill("broken");
  await expect(page.getByRole("status")).toHaveText("The search did not work: the disk is full");
  await box(page).fill("projects");
  await expect(page.getByRole("option", { name: /^Projects/ })).toBeVisible();
});

for (const theme of ["dark", "light"]) {
  test(`the search fits a small ${theme} window`, async ({ page, app }) => {
    await page.addInitScript((t) => localStorage.setItem("lumen.app", JSON.stringify({ state: { theme: t }, version: 1 })), theme);
    await page.setViewportSize({ width: 360, height: 560 });
    await page.goto(`${app.url}/projects/p1`);
    await page.getByRole("button", { name: "Archive project" }).waitFor();
    await expect(page.locator("html")).toHaveCSS("color-scheme", theme);
    await look(page, "beans");
    await expect(page.getByRole("status")).toHaveText("3 found");
    const dialog = page.getByRole("dialog");
    expect(await dialog.evaluate((d) => [d, ...d.querySelectorAll("*")].every((e) => e.getBoundingClientRect().right <= innerWidth + 1))).toBe(true);
    const frame = (await dialog.boundingBox())!;
    expect(frame.x).toBeGreaterThanOrEqual(0);
    expect(frame.y + frame.height).toBeLessThanOrEqual(560);
    await page.screenshot({ path: `${process.env.SHOTS ?? test.info().outputDir}/search-${theme}.png` });
  });
}
