import { Brain, ClipboardCheck, FlaskConical, Folder, FolderOpen, History, House, Library, ListChecks, MessageSquareText, MessagesSquare, Orbit, Settings, Share2 } from "lucide-react";
import { backend } from "@/api/backend-context";

export const screens = [
  { to: "/", label: "Home", icon: House, key: "h", developer: false, recorded: false },
  { to: "/ask", label: "Ask", icon: MessageSquareText, key: "1", developer: false, recorded: true },
  { to: "/knowledge", label: "Knowledge", icon: FolderOpen, key: "2", developer: false, recorded: false },
  { to: "/settings", label: "Settings", icon: Settings, key: "3", developer: false, recorded: true },
  { to: "/projects", label: "Projects", icon: Folder, key: "4", developer: false, recorded: false },
  { to: "/activity", label: "Activity", icon: History, key: "a", developer: false, recorded: false },
  { to: "/memory", label: "Memory", icon: Brain, key: "m", developer: false, recorded: false },
  { to: "/observatory", label: "Observatory", icon: Orbit, key: "5", developer: true, recorded: true },
  { to: "/lab", label: "Lab", icon: FlaskConical, key: "6", developer: true, recorded: true },
  { to: "/certify", label: "Certify", icon: ClipboardCheck, key: "7", developer: true, recorded: true },
  { to: "/review", label: "Review", icon: ListChecks, key: "8", developer: true, recorded: true },
  { to: "/share", label: "Share", icon: Share2, key: "9", developer: true, recorded: true },
  { to: "/corpus", label: "Documents", icon: Library, key: "0", developer: true, recorded: true },
  { to: "/chat", label: "Chat", icon: MessagesSquare, key: "c", developer: true, recorded: false },
] as const;

export const visibleScreens = (developerTools: boolean) =>
  screens.filter((s) => (developerTools || !s.developer) && (s.recorded || backend().mode === "live"));

export const screenNumber = (key: string) => {
  if (key === "0") return "10";
  return /\d/.test(key) ? `0${key}` : key.toUpperCase();
};
