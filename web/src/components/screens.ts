import { ClipboardCheck, FlaskConical, Folder, History, Library, ListChecks, MessageSquareText, Orbit, Settings, Share2 } from "lucide-react";
import { backend } from "@/api/backend-context";

export const screens = [
  { to: "/", label: "Ask", icon: MessageSquareText, key: "1", developer: false, recorded: true },
  { to: "/corpus", label: "Documents", icon: Library, key: "2", developer: false, recorded: true },
  { to: "/settings", label: "Settings", icon: Settings, key: "3", developer: false, recorded: true },
  { to: "/projects", label: "Projects", icon: Folder, key: "4", developer: false, recorded: false },
  { to: "/activity", label: "Activity", icon: History, key: "a", developer: false, recorded: false },
  { to: "/observatory", label: "Observatory", icon: Orbit, key: "5", developer: true, recorded: true },
  { to: "/lab", label: "Lab", icon: FlaskConical, key: "6", developer: true, recorded: true },
  { to: "/certify", label: "Certify", icon: ClipboardCheck, key: "7", developer: true, recorded: true },
  { to: "/review", label: "Review", icon: ListChecks, key: "8", developer: true, recorded: true },
  { to: "/share", label: "Share", icon: Share2, key: "9", developer: true, recorded: true },
] as const;

export const screenMark = (key: string) => (/^\d$/.test(key) ? `0${key}` : key.toUpperCase());

export const visibleScreens = (developerTools: boolean) =>
  screens.filter((s) => (developerTools || !s.developer) && (s.recorded || backend().mode === "live"));
