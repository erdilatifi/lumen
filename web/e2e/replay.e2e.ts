import { expect, test, type Page } from "@playwright/test";

const QUESTION = "What happens to a value when its owner goes out of scope?";
const FRAME_BUDGET_MS = Number(process.env.FRAME_BUDGET_MS ?? 100);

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
  await page.goto("./");
  await page.getByRole("button", { name: QUESTION }).first().click();

  const answer = page.getByRole("article");
  await expect(answer.getByRole("heading", { name: QUESTION })).toBeVisible();
  await expect(answer.getByText("Confidence")).toBeVisible({ timeout: 45_000 });
  await expect(answer.getByRole("img", { name: "supported" }).first()).toBeVisible();
  await expect(page.getByRole("complementary", { name: "Sources" }).getByRole("listitem").first()).toBeVisible();

  await answer.getByRole("button", { name: "Trace" }).click();
  const drawer = page.getByRole("dialog");
  await expect(drawer.getByText(QUESTION).first()).toBeVisible();
  await drawer.getByRole("button", { name: "Replay in Observatory" }).click();

  await expect(page).toHaveURL(/observatory.*mode=replay/);
  await expect(page.locator("canvas").first()).toBeVisible();
});

test("the Observatory renders the default index within the frame budget", async ({ page }) => {
  await page.goto("./observatory?mode=explore&view=3d");
  await expect(page.getByText("3,488 chunks · 231 docs · pca")).toBeVisible({ timeout: 45_000 });
  await expect(page.locator("canvas").first()).toBeVisible();
  await frameTimes(page, 30);
  const gaps = await frameTimes(page, 180);
  const p50 = percentile(gaps, 0.5);
  const p95 = percentile(gaps, 0.95);
  test.info().annotations.push({ type: "frame time", description: `p50 ${p50.toFixed(1)} ms, p95 ${p95.toFixed(1)} ms over ${gaps.length} frames` });
  expect(p95).toBeLessThan(FRAME_BUDGET_MS);
});
