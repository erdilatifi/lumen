import { expect, test, type Page } from "@playwright/test";
import type { ForgottenFacts } from "../src/api/types";
import { startLocalServer } from "./local-server";

let local: Awaited<ReturnType<typeof startLocalServer>>;
let answers: number;

const long = "A long address without a space: https://example.org/".padEnd(400, "x");

test.beforeEach(async () => {
  answers = 0;
  let facts = Array.from({ length: 200 }, (_, n) => ({
    id: `f${n + 1}`,
    workspace_id: "local",
    project_id: null,
    kind: "preference",
    statement: n === 0 ? long : `Preference number ${n + 1}.`,
    level: n % 2 ? 1 : 2,
    origin: n % 2 ? "conversation" : "user",
    status: "active",
    created_by: "owner",
    created_at: 1,
    updated_at: 1,
    local_only: n % 2 === 1,
  }));
  local = await startLocalServer(({ method, path, body }) => {
    if (path === "/v1/projects" || path === "/v1/conversations") return { json: [] };
    if (path === "/v1/facts") return { json: facts };
    const id = /^\/v1\/facts\/(f\d+)/.exec(path)?.[1];
    if (!id) return undefined;
    if (method === "DELETE") {
      facts = facts.filter((f) => f.id !== id);
      return { json: { ids: [id], answers, log_cleaned: true } satisfies ForgottenFacts };
    }
    facts = facts.map((f) => (f.id === id ? { ...f, level: 2, ...(body as object) } : f));
    return { json: facts.find((f) => f.id === id) };
  });
});
test.afterEach(() => local.stop());

const fits = (page: Page) => page.evaluate(() => [...document.querySelectorAll("main, main *")].every((e) => e.getBoundingClientRect().right <= window.innerWidth + 1));

test("one of 200 facts is found, confirmed, changed and forgotten with the keyboard", async ({ page }) => {
  await page.goto(`${local.url}/memory`);
  await expect(page.getByText("200 in memory")).toBeVisible();
  await page.getByLabel("Search").focus();
  await page.keyboard.type("number 150.");
  await expect(page.getByRole("status")).toHaveText("1 of 200 shown");

  for (let i = 0; i < 5; i++) await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Confirm: Preference number 150." })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Change: Preference number 150." })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByLabel("Text")).toBeFocused();
  await page.keyboard.press("End");
  await page.keyboard.type(" Really number 150.");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Change: Preference number 150. Really number 150." })).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Keep it" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Forget: Preference number 150. Really number 150." })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Keep it" })).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("status")).toBeFocused();
  await expect(page.getByRole("status")).toHaveText("Forgotten. 0 of 199 shown");
});

test("the memory screen fits a phone", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 640 });
  await page.goto(`${local.url}/memory`);
  await expect(page.getByText("200 in memory")).toBeVisible();
  expect(await fits(page)).toBe(true);
  await page.getByRole("button", { name: "Change: Preference number 2." }).click();
  expect(await fits(page)).toBe(true);
});

test("forgetting says how many answers used the fact", async ({ page }) => {
  answers = 2;
  await page.goto(`${local.url}/memory`);
  await page.getByRole("button", { name: "Forget: Preference number 2." }).click();
  await page.getByRole("button", { name: "Forget", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Forgotten. 2 answers used it and may still say it in other words. 199 in memory");
});
