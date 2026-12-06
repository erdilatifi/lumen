import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { ApiError } from "@/api/backend";
import { backend, storedApiKey } from "@/api/backend-context";
import { flagMissingKey } from "@/api/missing-key";
import { useApp } from "@/state/app";
import { KeyPrompt } from "./key-prompt";

const renderPrompt = () =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <KeyPrompt />
    </QueryClientProvider>,
  );

describe("KeyPrompt", () => {
  beforeEach(() => {
    localStorage.clear();
    useApp.setState({ needsKey: false });
  });

  afterEach(cleanup);

  it("stays hidden until the server answers 401", () => {
    flagMissingKey(new ApiError(404, { title: "Not Found" }));
    renderPrompt();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("asks for a key after a 401 and saves it for this browser", () => {
    flagMissingKey(new ApiError(401, { detail: "this server requires a bearer API key" }));
    renderPrompt();
    expect(screen.getByRole("alert")).toHaveTextContent("This server needs an API key");
    fireEvent.change(screen.getByLabelText("API key"), { target: { value: " lmn_abc " } });
    fireEvent.click(screen.getByRole("button", { name: "Use key" }));
    expect(storedApiKey()).toBe("lmn_abc");
    expect(useApp.getState().needsKey).toBe(false);
    expect(backend().mode).toBe("live");
  });

  it("says when a saved key was refused", () => {
    localStorage.setItem("lumen.apiKey", "lmn_old");
    flagMissingKey(new ApiError(401, {}));
    renderPrompt();
    expect(screen.getByRole("alert")).toHaveTextContent("refused the API key saved in this browser");
  });
});
