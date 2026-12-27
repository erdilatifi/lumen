import { expect, test, type Page } from "@playwright/test";
import { startLocalServer } from "./local-server";

let local: Awaited<ReturnType<typeof startLocalServer>>;

test.beforeEach(async () => {
  local = await startLocalServer(({ method, path, body }) =>
    method === "POST" && path === "/v1/collections" ? { json: { id: "c-new", document_count: 0, default_index_id: null, created_at: 1, ...(body as object) } } : undefined,
  );
});
test.afterEach(() => local.stop());

async function loseTheNetwork(page: Page) {
  const session = await page.context().newCDPSession(page);
  await session.send("Network.enable");
  await session.send("Network.overrideNetworkState", { offline: true, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  await expect.poll(() => page.evaluate(() => navigator.onLine)).toBe(false);
}

test("the app keeps reading from and writing to the local server while the computer is offline", async ({ page }) => {
  await page.goto(`${local.url}/help`);
  await expect(page.getByRole("button", { name: "live" })).toBeVisible();
  await loseTheNetwork(page);
  local.requests.length = 0;

  await page.getByRole("link", { name: "Documents" }).click();
  await expect.poll(() => local.requests).toContainEqual(expect.stringMatching(/^GET .v1.collections.[^/]+.documents$/));
  await expect(page.getByRole("button", { name: "live" })).toBeVisible();

  await page.getByRole("textbox", { name: /collection/i }).fill("notes");
  await page.getByRole("button", { name: "Create" }).click();
  await expect.poll(() => local.requests).toContain("POST /v1/collections");
});

const motion = (page: Page) =>
  page.evaluate(async () => {
    let frames = 0;
    const request = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = (callback) => {
      frames++;
      return request(callback);
    };
    await new Promise((resolve) => setTimeout(resolve, 1000));
    window.requestAnimationFrame = request;
    return { frames, animations: document.getAnimations().filter((a) => a.playState === "running").length };
  });

test("an idle window stops moving and wakes with the pointer", async ({ page }) => {
  await page.goto(`${local.url}/ask`);
  await expect(page.getByRole("button", { name: "live" })).toBeVisible();
  await expect(page.locator("canvas")).toBeVisible();
  await expect.poll(async () => (await motion(page)).frames).toBeGreaterThan(0);
  await expect.poll(() => motion(page), { timeout: 40_000 }).toEqual({ frames: 0, animations: 0 });
  await page.mouse.move(300, 300);
  expect((await motion(page)).frames).toBeGreaterThan(0);
});
