import { MutationCache, QueryCache, QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { RouterProvider } from "@tanstack/react-router";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { flagMissingKey } from "@/api/missing-key";
import { TooltipProvider } from "@/components/ui/tooltip";
import { router } from "./router";
import { applyTheme, useApp } from "./state/app";
import "./styles.css";

const client = new QueryClient({
  queryCache: new QueryCache({ onError: flagMissingKey }),
  mutationCache: new MutationCache({ onError: flagMissingKey }),
  defaultOptions: { queries: { staleTime: 30_000, retry: 1, refetchOnWindowFocus: false } },
});

applyTheme(useApp.getState().theme);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <QueryClientProvider client={client}>
      <TooltipProvider>
        <RouterProvider router={router} />
      </TooltipProvider>
    </QueryClientProvider>
  </StrictMode>,
);
