import { readFile } from "node:fs/promises";
import { expect, test as base, type Page } from "@playwright/test";
import { chatServer, realServer, type ChatServer } from "./chat-server";

const LEASE_ENDS_MS = realServer ? 100_000 : 10_000;

const LOST_REQUEST = /^Failed to load resource/;

const test = base.extend<{ server: ChatServer }>({
  server: async ({ browserName }, provide, info) => {
    const server = chatServer(info.outputPath(`data-${browserName}`), 7900 + info.parallelIndex);
    await server.start();
    await provide(server);
    await server.crash();
  },
  page: async ({ page }, provide) => {
    const problems: string[] = [];
    page.on("pageerror", (e) => problems.push(e.message));
    page.on("console", (m) => ["error", "warning"].includes(m.type()) && !LOST_REQUEST.test(m.text()) && problems.push(m.text()));
    await provide(page);
    expect(problems).toEqual([]);
  },
});

const question = (page: Page) => page.getByRole("textbox", { name: "Question" });
const answers = (page: Page) => page.getByRole("article", { name: "Answer", exact: true });
const chats = (page: Page) => page.getByRole("navigation", { name: "Chats" });

async function ask(page: Page, text: string) {
  await question(page).fill(text);
  await question(page).press("Enter");
}

const STATUS_LINE = /Writing…|Looking for an answer…|This answer is being written in another window\./i;

async function someWords(page: Page) {
  const written = async () => (await answers(page).last().innerText()).replace(STATUS_LINE, "").trim().split(/\s+/).length;
  await expect.poll(written, { timeout: 20_000 }).toBeGreaterThan(5);
}

async function answered(page: Page, count: number) {
  await expect(answers(page)).toHaveCount(count);
  await expect(answers(page).last().getByRole("button", { name: "Try again" })).toBeEnabled({ timeout: 20_000 });
}

test("a conversation is asked, continued, renamed, found, saved and deleted", async ({ page, server }) => {
  await page.goto(`${server.url}/chat`);
  await expect(question(page)).toBeFocused();
  await ask(page, "What do beans need?");
  await answered(page, 1);
  await expect(page.getByRole("heading", { name: "What do beans need?" })).toBeVisible();
  await expect(question(page)).toBeFocused();
  await ask(page, "And tomatoes?");
  await answered(page, 2);

  await page.reload();
  await answered(page, 2);
  await expect(page.getByRole("article", { name: "Your question" })).toHaveText([/What do beans need/, /And tomatoes/]);

  const downloading = page.waitForEvent("download");
  await page.getByRole("button", { name: "Save this chat as a file" }).click();
  const download = await downloading;
  expect(download.suggestedFilename()).toBe("What-do-beans-need.md");
  const saved = await readFile(await download.path(), "utf8");
  expect(saved).toContain("# What do beans need?");
  expect(saved).toContain("**You:** And tomatoes?");

  await chats(page).getByRole("button", { name: "Rename What do beans need?" }).click();
  await page.getByRole("textbox", { name: "New name" }).fill("Garden plan");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Garden plan" })).toBeVisible();

  await chats(page).getByRole("button", { name: "New chat" }).click();
  await ask(page, "Where is the shed?");
  await answered(page, 1);
  const search = page.getByRole("searchbox", { name: "Search chats by name" });
  await search.fill("GARDEN");
  await expect(chats(page).getByRole("listitem")).toHaveCount(1);
  await chats(page).getByRole("button", { name: /^Garden plan/ }).click();
  await answered(page, 2);
  await chats(page).getByRole("button", { name: "Delete Garden plan" }).click();
  await expect(chats(page).getByRole("button", { name: "Keep" })).toBeFocused();
  await chats(page).getByRole("button", { name: "Delete", exact: true }).click();
  await expect(page.getByRole("heading", { name: "New chat" })).toBeVisible();
  await search.fill("");
  await expect(chats(page).getByRole("listitem")).toHaveText([/Where is the shed/]);
});

test("a stopped answer keeps what was written", async ({ page, server }) => {
  await page.goto(`${server.url}/chat`);
  await ask(page, "Tell me a long story");
  await someWords(page);
  await page.keyboard.press("Escape");
  await expect(answers(page)).toContainText("Stopped.");
  await page.reload();
  await expect(answers(page)).toContainText("Stopped. This part was written and not checked.", { timeout: LEASE_ENDS_MS });
  await expect(answers(page).getByRole("button", { name: "Try again" })).toBeEnabled();
});

test("a question can be edited and an answer asked for again, and the old ones stay", async ({ page, server }) => {
  test.skip(realServer && !process.env.LUMEN_KNOWS_PARENTS, "this Lumen does not take parent_id yet");
  await page.goto(`${server.url}/chat`);
  await ask(page, "First wording");
  await answered(page, 1);
  await answers(page).getByRole("button", { name: "Try again" }).click();
  await expect(page.getByRole("group", { name: "Versions of this answer" })).toContainText("2 of 2");
  await answered(page, 1);
  await page.getByRole("button", { name: "Earlier answer" }).click();
  await expect(page.getByRole("group", { name: "Versions of this answer" })).toContainText("1 of 2");

  await page.getByRole("button", { name: "Edit" }).click();
  const edit = page.getByRole("textbox", { name: "Edit your question" });
  await expect(edit).toBeFocused();
  await edit.fill("Second wording");
  await edit.press("Enter");
  const asked = page.getByRole("article", { name: "Your question" });
  const wordings = page.getByRole("group", { name: "Versions of this question" });
  await expect(wordings).toContainText("2 of 2");
  await answered(page, 1);
  await expect(asked).toHaveText([/Second wording/]);
  await page.getByRole("button", { name: "Earlier question" }).click();
  await expect(asked).toHaveText([/First wording/]);

  await ask(page, "Follow up on the first");
  await answered(page, 2);
  await page.reload();
  await answered(page, 2);
  await expect(asked).toHaveText([/First wording/, /Follow up on the first/]);
});

test("a restart in the middle of an answer loses nothing that was written", async ({ page, server }) => {
  test.setTimeout(LEASE_ENDS_MS + 60_000);
  await page.goto(`${server.url}/chat`);
  await ask(page, "Tell me a long story");
  await someWords(page);
  await page.waitForTimeout(600);
  await server.crash();
  await expect(answers(page).getByRole("alert")).toContainText("The connection to Lumen was lost");
  await expect(answers(page)).toContainText("This part was written and not checked.");
  await server.start();
  await page.reload();
  await expect(page.getByRole("article", { name: "Your question" })).toHaveText([/Tell me a long story/]);
  await expect(answers(page)).toContainText("Stopped. This part was written and not checked.", { timeout: LEASE_ENDS_MS });
  await ask(page, "Are you back?");
  await answered(page, 2);
});

test("two windows show the same conversation", async ({ page, context, server }) => {
  await page.goto(`${server.url}/chat`);
  await ask(page, "What do beans need?");
  await answered(page, 1);
  const other = await context.newPage();
  await other.goto(page.url());
  await answered(other, 1);

  await ask(page, "Tell me a long story");
  await expect(answers(other)).toHaveCount(2);
  await expect(answers(other).last()).toContainText("being written in another window");
  await someWords(other);
  await page.getByRole("button", { name: "Stop" }).click();
  await expect(answers(other).last()).toContainText("Stopped.", { timeout: LEASE_ENDS_MS });

  await ask(other, "And tomatoes?");
  await answered(other, 3);
  await answered(page, 3);
  await chats(other).getByRole("button", { name: "Delete What do beans need?" }).click();
  await chats(other).getByRole("button", { name: "Delete", exact: true }).click();
  await expect(page.getByText("This chat is not here")).toBeVisible();
});

test("everything works with the keyboard alone", async ({ page, server }) => {
  await page.goto(`${server.url}/chat`);
  await expect(question(page)).toBeFocused();
  await page.keyboard.type("line one");
  await page.keyboard.press("Shift+Enter");
  await page.keyboard.type("line two");
  await expect(question(page)).toHaveValue("line one\nline two");
  await page.keyboard.press("Enter");
  await answered(page, 1);

  const reach = async (name: string) => {
    for (let i = 0; i < 60; i++) {
      await page.keyboard.press("Shift+Tab");
      const at = page.locator(":focus");
      if ((await at.count()) && ((await at.getAttribute("aria-label")) ?? (await at.innerText())).trim() === name) return;
    }
    throw new Error(`the keyboard does not reach ${name}`);
  };
  await reach("Try again");
  await reach("Edit");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("textbox", { name: "Edit your question" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("textbox", { name: "Edit your question" })).toHaveCount(0);
  await question(page).focus();
  await reach("Rename line one line two");
  await page.keyboard.press("Enter");
  await page.keyboard.type("Renamed");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Renamed" })).toBeVisible();
});

for (const theme of ["dark", "light"]) {
  test(`a small ${theme} window shows the chat and opens the list on request`, async ({ page, server }) => {
    await page.addInitScript((t) => localStorage.setItem("lumen.app", JSON.stringify({ state: { theme: t, developerTools: true }, version: 1 })), theme);
    await page.setViewportSize({ width: 360, height: 560 });
    await page.goto(`${server.url}/chat`);
    await expect(page.locator("html")).toHaveCSS("color-scheme", theme);
    await ask(page, "What do beans need in a verylongwordwithoutanyspacesthatcouldpushthepagewiderthanthewindowitself?");
    await answered(page, 1);
    await expect(chats(page)).toHaveCount(0);
    const wider = await page.evaluate(() => [...document.querySelectorAll("main, main *")].filter((e) => e.getBoundingClientRect().right > innerWidth + 1 && !e.closest("[aria-hidden]")).length);
    expect(wider).toBe(0);
    expect((await page.getByRole("link", { name: "Lumen home" }).boundingBox())!.height).toBeGreaterThan(47);
    await expect(page.getByRole("button", { name: "Ask", exact: true })).toBeInViewport();
    await page.getByRole("button", { name: "Chats" }).click();
    await chats(page).getByRole("button", { name: "New chat" }).click();
    await expect(chats(page)).toHaveCount(0);
    await expect(page.getByRole("heading", { name: "New chat" })).toBeVisible();
  });
}

test("files are added to the project and pictures are refused in plain words", async ({ page, server }) => {
  await page.goto(`${server.url}/chat`);
  await page.getByLabel("Files to add").setInputFiles([
    { name: "beds.md", mimeType: "text/markdown", buffer: Buffer.from("# Beds") },
    { name: "photo.png", mimeType: "image/png", buffer: Buffer.from("x") },
  ]);
  await expect(page.getByText(/^Added to (docs|Files): beds.md/)).toBeVisible();
  await expect(page.getByText("Pictures cannot be added yet.")).toBeVisible();
});
