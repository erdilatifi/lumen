import { createRootRoute, createRoute, createRouter } from "@tanstack/react-router";
import { lazy, Suspense } from "react";
import { Shell } from "@/components/shell";
import { Skeleton } from "@/components/ui/misc";
import { AskScreen } from "@/screens/ask";

const Observatory = lazy(() => import("@/screens/observatory"));
const Lab = lazy(() => import("@/screens/lab"));
const Corpus = lazy(() => import("@/screens/corpus"));
const Settings = lazy(() => import("@/screens/settings"));

const fallback = (
  <div className="space-y-3 p-8">
    <Skeleton className="h-8 w-64" />
    <Skeleton className="h-72" />
  </div>
);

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
    component: () => (
      <Suspense fallback={fallback}>
        <Observatory />
      </Suspense>
    ),
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/lab",
    validateSearch: (s: Record<string, unknown>): { tab?: string; experiment?: string } => ({
      tab: typeof s.tab === "string" ? s.tab : undefined,
      experiment: typeof s.experiment === "string" ? s.experiment : undefined,
    }),
    component: () => (
      <Suspense fallback={fallback}>
        <Lab />
      </Suspense>
    ),
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/corpus",
    component: () => (
      <Suspense fallback={fallback}>
        <Corpus />
      </Suspense>
    ),
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/settings",
    component: () => (
      <Suspense fallback={fallback}>
        <Settings />
      </Suspense>
    ),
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
