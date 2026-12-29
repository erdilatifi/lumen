import { RouterProvider, createMemoryHistory, createRootRoute, createRouter } from "@tanstack/react-router";
import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { ModeEmpty } from "./mode-empty";

function renderAt(mode: "replay" | "eval") {
  const rootRoute = createRootRoute({ component: () => <ModeEmpty mode={mode} /> });
  const router = createRouter({ routeTree: rootRoute, history: createMemoryHistory({ initialEntries: ["/observatory"] }) });
  render(<RouterProvider router={router} />);
}

it("points an empty query replay at the ask page", async () => {
  renderAt("replay");
  expect(await screen.findByRole("link", { name: "Ask one" })).toHaveAttribute("href", "/ask");
});

it("points an empty eval overlay at the lab", async () => {
  renderAt("eval");
  expect(await screen.findByRole("link", { name: "Run one in the Lab" })).toHaveAttribute("href", "/lab");
});
