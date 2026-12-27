import { QueryClientProvider } from "@tanstack/react-query";
import { RouterProvider } from "@tanstack/react-router";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { createClient } from "@/api/client";
import { TooltipProvider } from "@/components/ui/tooltip";
import { router } from "./router";
import { applyTheme, useApp } from "./state/app";
import "./styles.css";

const client = createClient();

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
