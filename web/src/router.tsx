import { createHashHistory, createRootRoute, createRoute, createRouter } from "@tanstack/react-router";
import { replayOnly } from "@/api/backend-context";
import { Shell } from "@/components/shell";
import { AskScreen } from "@/screens/ask";
import { HomeScreen } from "@/screens/home";
import { ActivityScreen, CertifyScreen, ChatScreen, CorpusScreen, HelpScreen, KnowledgeScreen, LabScreen, MemoryScreen, ObservatoryScreen, ProjectScreen, ProjectsScreen, RepositoryScreen, ReviewScreen, SettingsScreen, ShareScreen, SkillsScreen, TaskReviewScreen } from "@/screens/lazy";

const root = createRootRoute({ component: Shell });

export interface ObservatorySearch {
  mode?: "explore" | "replay" | "eval" | "morph";
  trace?: string;
  view?: "3d" | "2d" | "table";
}

export interface HomeSearch {
  project?: string;
  starter?: string;
  result?: string;
}

const routes = [
  createRoute({
    getParentRoute: () => root,
    path: "/",
    validateSearch: (s: Record<string, unknown>): HomeSearch => ({
      project: typeof s.project === "string" ? s.project : undefined,
      starter: typeof s.starter === "string" ? s.starter : undefined,
      result: typeof s.result === "string" ? s.result : undefined,
    }),
    component: HomeScreen,
  }),
  createRoute({ getParentRoute: () => root, path: "/ask", component: AskScreen }),
  createRoute({
    getParentRoute: () => root,
    path: "/observatory",
    validateSearch: (s: Record<string, unknown>): ObservatorySearch => ({
      mode: ["explore", "replay", "eval", "morph"].includes(String(s.mode)) ? (s.mode as ObservatorySearch["mode"]) : undefined,
      trace: typeof s.trace === "string" ? s.trace : undefined,
      view: ["3d", "2d", "table"].includes(String(s.view)) ? (s.view as ObservatorySearch["view"]) : undefined,
    }),
    component: ObservatoryScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/chat",
    validateSearch: (s: Record<string, unknown>): { c?: string; project?: string; r?: string; ask?: string } => ({
      ask: typeof s.ask === "string" ? s.ask : undefined,
      r: typeof s.r === "string" ? s.r : undefined,
      c: typeof s.c === "string" ? s.c : undefined,
      project: typeof s.project === "string" ? s.project : undefined,
    }),
    component: ChatScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/lab",
    validateSearch: (s: Record<string, unknown>): { tab?: string; experiment?: string } => ({
      tab: typeof s.tab === "string" ? s.tab : undefined,
      experiment: typeof s.experiment === "string" ? s.experiment : undefined,
    }),
    component: LabScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/knowledge",
    component: KnowledgeScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/corpus",
    validateSearch: (s: Record<string, unknown>): { document?: string } => ({ document: typeof s.document === "string" ? s.document : undefined }),
    component: CorpusScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/projects",
    component: ProjectsScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/projects/$id",
    component: ProjectScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/projects/$id/code",
    component: RepositoryScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/tasks/$id/changes",
    component: TaskReviewScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/activity",
    component: ActivityScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/memory",
    component: MemoryScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/settings",
    component: SettingsScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/help",
    component: HelpScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/skills",
    component: SkillsScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/certify",
    validateSearch: (s: Record<string, unknown>): { reviewer?: string } => ({
      reviewer: typeof s.reviewer === "string" && /^[a-z0-9-]{1,32}$/.test(s.reviewer) ? s.reviewer : undefined,
    }),
    component: CertifyScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/review",
    component: ReviewScreen,
  }),
  createRoute({
    getParentRoute: () => root,
    path: "/share",
    component: ShareScreen,
  }),
];

export const router = createRouter({
  routeTree: root.addChildren(routes),
  ...(replayOnly() ? { history: createHashHistory() } : { basepath: import.meta.env.BASE_URL }),
  defaultPreload: "intent",
});

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
