import { createRootRoute, createRoute, createRouter } from "@tanstack/react-router";
import { Shell } from "@/components/shell";
import { AskScreen } from "@/screens/ask";
import { CorpusRoute, LabRoute, ObservatoryRoute, SettingsRoute } from "@/screens/lazy";

const root = createRootRoute({ component: Shell });

export interface ObservatorySearch {
  mode?: "explore" | "replay" | "eval" | "morph";
  trace?: string;
  view?: "3d" | "2d" | "table";
}

const routes = [
  createRoute({ getParentRoute: () => root, path: "/", component: AskScreen }),
  createRoute({
    getParentRoute: () => root,
    path: "/observatory",
    validateSearch: (s: Record<string, unknown>): ObservatorySearch => ({
      mode: ["explore", "replay", "eval", "morph"].includes(String(s.mode)) ? (s.mode as ObservatorySearch["mode"]) : undefined,
      trace: typeof s.trace === "string" ? s.trace : undefined,
      view: ["3d", "2d", "table"].includes(String(s.view)) ? (s.view as ObservatorySearch["view"]) : undefined,
    }),
    component: ObservatoryRoute,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/lab",
    validateSearch: (s: Record<string, unknown>): { tab?: string; experiment?: string } => ({
      tab: typeof s.tab === "string" ? s.tab : undefined,
      experiment: typeof s.experiment === "string" ? s.experiment : undefined,
    }),
    component: LabRoute,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/corpus",
    component: CorpusRoute,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/settings",
    component: SettingsRoute,
  }),
];

export const router = createRouter({
  routeTree: root.addChildren(routes),
  basepath: import.meta.env.BASE_URL,
  defaultPreload: "intent",
});

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
