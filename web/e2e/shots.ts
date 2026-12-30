import { chromium } from "@playwright/test";

const BASE = process.env.SHOTS_URL ?? "http://127.0.0.1:4174/";
const OUT = process.env.SHOTS_DIR ?? "../docs/images";
const QUESTION = "What happens to a value when its owner goes out of scope?";

const browser = await chromium.launch({ channel: process.env.PLAYWRIGHT_CHANNEL });
const page = await browser.newPage({ viewport: { width: 1440, height: 860 }, deviceScaleFactor: 1.5, colorScheme: "dark" });

await page.goto(BASE);
await page.getByRole("button", { name: QUESTION }).first().click();
const answer = page.getByRole("article");
await answer.getByText("Backed by sources").waitFor({ timeout: 60_000 });
await page.getByRole("button", { name: "Stop" }).waitFor({ state: "hidden", timeout: 60_000 });
await answer.getByRole("heading").first().scrollIntoViewIfNeeded();
await page.waitForTimeout(1500);
await page.screenshot({ path: `${OUT}/ask.png` });

await answer.getByRole("button", { name: "Details" }).click();
await page.getByRole("dialog").waitFor();
await page.waitForTimeout(1000);
await page.screenshot({ path: `${OUT}/trace.png` });
await page.keyboard.press("Escape");

await page.evaluate(() => {
  const saved = JSON.parse(localStorage.getItem("lumen.app") ?? "{}");
  localStorage.setItem("lumen.app", JSON.stringify({ ...saved, state: { ...saved.state, developerTools: true } }));
});
await page.goto(`${BASE}#/observatory`);
await page.reload();
const tune = page.getByRole("button", { name: "Tune" });
await tune.waitFor();
if ((await tune.getAttribute("aria-expanded")) === "true") await tune.click();
await page.waitForTimeout(6000);
await page.screenshot({ path: `${OUT}/observatory.png` });

await browser.close();
