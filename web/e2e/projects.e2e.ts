import { expect, test, type Page } from "@playwright/test";
import { startLocalServer } from "./local-server";

interface Project {
  id: string;
  name: string;
  goal: string;
  instructions: string;
  llm_policy: string;
  status: string;
}

let local: Awaited<ReturnType<typeof startLocalServer>>;

test.beforeEach(async () => {
  const projects: Project[] = [];
  const files = new Set<string>();
  const notes = { id: "c-notes", name: "notes", llm_policy: "local_only", document_count: 3, default_index_id: null, created_at: 1 };
  local = await startLocalServer(({ method, path, body }) => {
    if (path === "/v1/collections") return { json: [notes] };
    if (path === "/v1/projects") {
      if (method === "GET") return { json: projects };
      const project: Project = { id: `p${projects.length + 1}`, name: "", goal: "", instructions: "", llm_policy: "local_only", status: "active", ...(body as object) };
      projects.push(project);
      return { status: 201, json: project };
    }
    if (path === "/v1/conversations") return { json: [] };
    const project = projects.find((p) => path.startsWith(`/v1/projects/${p.id}`));
    if (!project) return undefined;
    if (method === "PATCH") return { json: Object.assign(project, body) };
    if (method === "PUT" || method === "DELETE") {
      files[method === "PUT" ? "add" : "delete"](notes.id);
      return { status: 204 };
    }
    if (path.endsWith("/collections")) return { json: { collections: files.size ? [{ collection: notes, display_name: notes.name, access: "read", llm_policy: "local_only" }] : [], hidden: 0 } };
    return { json: project };
  });
});
test.afterEach(() => local.stop());

const fits = (page: Page) => page.evaluate(() => [...document.querySelectorAll("main, main *")].every((e) => e.getBoundingClientRect().right <= window.innerWidth + 1));

test("a project is created, filled in, given files, archived and brought back", async ({ page }) => {
  await page.goto(local.url);
  await page.getByRole("link", { name: "Projects" }).click();
  await expect(page.getByText("No projects yet.")).toBeVisible();
  await page.getByLabel("New project").fill("Garden");
  await page.getByRole("button", { name: "Create" }).click();
  await expect(page.getByRole("heading", { name: "Garden", level: 1 })).toBeVisible();

  await page.getByLabel("Goal").fill("Plan the beds");
  await page.getByLabel("Instructions").fill("Be brief");
  await page.getByText("Allow online models").click();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Saved", { exact: true })).toBeVisible();
  await page.getByLabel("Add a collection").selectOption("notes");
  await page.getByRole("button", { name: "Add", exact: true }).click();
  await expect(page.getByRole("button", { name: "Open notes" })).toBeVisible();

  await page.reload();
  await expect(page.getByLabel("Goal")).toHaveValue("Plan the beds");
  await expect(page.getByRole("radio", { name: /Allow online models/ })).toBeChecked();
  await expect(page.getByRole("button", { name: "Open notes" })).toBeVisible();

  await page.getByRole("button", { name: "Archive project" }).click();
  await expect(page.getByLabel("Goal")).toBeDisabled();
  await page.getByRole("link", { name: "All projects" }).click();
  await expect(page.getByRole("list", { name: "Projects" })).toHaveCount(0);
  await page.getByRole("button", { name: "Show archived (1)" }).click();
  await page.getByRole("link", { name: /Garden/ }).click();
  await page.getByRole("button", { name: "Bring back" }).click();
  await expect(page.getByLabel("Goal")).toBeEnabled();
});

test("a project can be made and changed with the keyboard alone", async ({ page }) => {
  await page.goto(`${local.url}/projects`);
  await page.getByLabel("New project").focus();
  await page.keyboard.type("Garden");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Garden", level: 1 })).toBeVisible();
  await page.getByLabel("Name").focus();
  await page.keyboard.press("Tab");
  await expect(page.getByLabel("Goal")).toBeFocused();
  await page.keyboard.type("Plan the beds");
  await page.keyboard.press("Tab");
  await expect(page.getByLabel("Instructions")).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("radio", { name: /Only on this computer/ })).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("radio", { name: /Ask each time/ })).toBeChecked();
  await page.keyboard.press("ArrowDown");
  await expect(page.getByRole("radio", { name: /Allow online models/ })).toBeChecked();
  expect(local.requests.filter((r) => r.startsWith("PATCH"))).toEqual([]);
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Save" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByText("Saved", { exact: true })).toBeVisible();
});

test("closing the window asks only while changes are unsaved", async ({ page }) => {
  const asked: string[] = [];
  page.on("dialog", (dialog) => {
    asked.push(dialog.type());
    void dialog.accept();
  });
  await page.goto(`${local.url}/projects`);
  await page.getByLabel("New project").fill("Garden");
  await page.getByRole("button", { name: "Create" }).click();
  await page.getByLabel("Goal").fill("Plan the beds");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Saved", { exact: true })).toBeVisible();
  await page.reload();
  expect(asked).toEqual([]);
  await page.getByLabel("Goal").fill("Plan the paths");
  const closed = page.waitForEvent("close");
  await page.close({ runBeforeUnload: true });
  await closed;
  expect(asked).toEqual(["beforeunload"]);
});

for (const theme of ["light", "dark"] as const) {
  test(`both project screens fit a small ${theme} window`, async ({ page }, info) => {
    await page.setViewportSize({ width: 360, height: 640 });
    await page.addInitScript((t) => localStorage.setItem("lumen.app", JSON.stringify({ state: { theme: t }, version: 1 })), theme);
    await page.goto(`${local.url}/projects`);
    await page.getByLabel("New project").fill("AVeryLongProjectNameWithoutAnySpaces".repeat(4));
    expect(await fits(page)).toBe(true);
    await page.getByRole("button", { name: "Create" }).click();
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    await expect(page.getByLabel("Add a collection")).toBeAttached();
    expect(await fits(page)).toBe(true);
    await page.screenshot({ path: info.outputPath("project.png") });
    await page.getByRole("link", { name: "All projects" }).click();
    await expect(page.getByRole("list", { name: "Projects" })).toBeVisible();
    expect(await fits(page)).toBe(true);
    await page.screenshot({ path: info.outputPath("projects.png") });
  });
}
