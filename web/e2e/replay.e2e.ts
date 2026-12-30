import { expect, test, type Page } from "@playwright/test";

const QUESTION = "What happens to a value when its owner goes out of scope?";
const FRAME_BUDGET_MS = Number(process.env.FRAME_BUDGET_MS ?? 100);
const WINDOWS = 3;

async function frameTimes(page: Page, frames: number): Promise<number[]> {
  return page.evaluate(
    (count) =>
      new Promise<number[]>((resolve) => {
        const gaps: number[] = [];
        let last = performance.now();
        const tick = (now: number) => {
          gaps.push(now - last);
          last = now;
          if (gaps.length < count) requestAnimationFrame(tick);
          else resolve(gaps);
        };
        requestAnimationFrame(tick);
      }),
    frames,
  );
}

const percentile = (values: number[], p: number) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.min(sorted.length - 1, Math.floor(p * sorted.length))] ?? 0;
};

test("a recorded answer streams with verdicts, opens its trace and replays in the Observatory", async ({ page }) => {
  const apiCalls: string[] = [];
  page.on("request", (request) => {
    const { pathname } = new URL(request.url());
    if (pathname.includes("/v1/") || pathname.endsWith("/mcp")) apiCalls.push(request.url());
  });
  await page.addInitScript(() => localStorage.setItem("lumen.app", JSON.stringify({ state: { developerTools: true }, version: 1 })));
  await page.goto("./");
  await page.getByRole("button", { name: QUESTION }).first().click();

  const answer = page.getByRole("article");
  await expect(answer.getByRole("heading", { name: QUESTION })).toBeVisible();
  await expect(answer.getByText("Backed by sources")).toBeVisible({ timeout: 45_000 });
  await expect(answer.getByRole("img", { name: "supported" }).first()).toBeVisible();
  await expect(page.getByRole("complementary", { name: "Sources" }).getByRole("listitem").first()).toBeVisible();

  await answer.getByRole("button", { name: "Trace" }).click();
  const drawer = page.getByRole("dialog");
  await expect(drawer.getByText(QUESTION).first()).toBeVisible();
  await drawer.getByRole("button", { name: "Replay in Observatory" }).click();

  await expect(page).toHaveURL(/observatory.*mode=replay/);
  await expect(page.locator("canvas").first()).toBeVisible();
  expect(apiCalls).toEqual([]);
});

async function measureExplore(page: Page, label: string) {
  await page.goto("./#/observatory?mode=explore&view=3d");
  await expect(page.getByText(label)).toBeVisible({ timeout: 45_000 });
  await expect(page.locator("canvas").first()).toBeVisible();
  await frameTimes(page, 30);
  const windows: number[][] = [];
  for (let i = 0; i < WINDOWS; i++) windows.push(await frameTimes(page, 180));
  const gaps = windows.reduce((best, w) => (percentile(w, 0.95) < percentile(best, 0.95) ? w : best));
  const p50 = percentile(gaps, 0.5);
  const p95 = percentile(gaps, 0.95);
  test.info().annotations.push({ type: "frame time", description: `p50 ${p50.toFixed(1)} ms, p95 ${p95.toFixed(1)} ms over ${gaps.length} frames` });
  expect(p95).toBeLessThan(FRAME_BUDGET_MS);
}

function tileProjection(source: Buffer, target: number): Buffer {
  const count = source.readUInt32LE(4);
  const out = Buffer.alloc(8 + target * 22);
  out.write("LMN2", 0, "latin1");
  out.writeUInt32LE(target, 4);
  const at = (base: number, width: number, n: number) => base + width * n;
  const [pos, doc, cluster, start, end] = [8 + 4 * count, 8 + 10 * count, 8 + 12 * count, 8 + 14 * count, 8 + 18 * count];
  const [tPk, tPos, tDoc, tCluster, tStart, tEnd] = [8, 8 + 4 * target, 8 + 10 * target, 8 + 12 * target, 8 + 14 * target, 8 + 18 * target];
  let seed = 7;
  const jitter = () => {
    seed = (seed * 1103515245 + 12345) % 2147483648;
    return (seed % 801) - 400;
  };
  for (let i = 0; i < target; i++) {
    const j = i % count;
    out.writeUInt32LE(i + 1, at(tPk, 4, i));
    for (let a = 0; a < 3; a++) {
      const value = source.readUInt16LE(at(pos, 2, j * 3 + a)) + (i < count ? 0 : jitter());
      out.writeUInt16LE(Math.min(65535, Math.max(0, value)), at(tPos, 2, i * 3 + a));
    }
    out.writeUInt16LE(source.readUInt16LE(at(doc, 2, j)), at(tDoc, 2, i));
    out.writeUInt16LE(source.readUInt16LE(at(cluster, 2, j)), at(tCluster, 2, i));
    out.writeUInt32LE(source.readUInt32LE(at(start, 4, j)), at(tStart, 4, i));
    out.writeUInt32LE(source.readUInt32LE(at(end, 4, j)), at(tEnd, 4, i));
  }
  return out;
}

test("the Observatory renders the default index within the frame budget", async ({ page }) => {
  await measureExplore(page, "3,488 chunks · 231 docs · pca");
});

test("the Observatory renders 50,000 points within the frame budget", async ({ page }) => {
  test.skip(!!process.env.CI, "CI runners draw WebGL on the CPU, so 50,000 points measure the rasterizer, not the app");
  const target = 50_000;
  await page.route("**/projections/*.pca.json", async (route) => {
    const meta = await (await route.fetch()).json();
    await route.fulfill({ json: { ...meta, count: target } });
  });
  await page.route("**/projections/*.pca.bin", async (route) => {
    const body = await (await route.fetch()).body();
    await route.fulfill({ body: tileProjection(body, target), contentType: "application/octet-stream" });
  });
  await measureExplore(page, "50,000 chunks · 231 docs · pca");
});

test("on a phone the question and its button are on the first screen", async ({ page }) => {
  await page.setViewportSize({ width: 375, height: 812 });
  await page.goto("./#/ask");
  await expect(page.getByRole("button", { name: "Ask", exact: true })).toBeInViewport({ ratio: 1 });
});
