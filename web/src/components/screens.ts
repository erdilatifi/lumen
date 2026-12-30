import { Brain, ClipboardCheck, FlaskConical, Folder, FolderOpen, History, House, Library, ListChecks, MessageSquareText, MessagesSquare, Orbit, Settings, Share2 } from "lucide-react";
import { backend } from "@/api/backend-context";
import { SCREENS_WORDS } from "@/text/screens";

export const screens = [
  { to: "/", label: SCREENS_WORDS.home, icon: House, key: "h", developer: false, recorded: false },
  { to: "/ask", label: SCREENS_WORDS.ask, icon: MessageSquareText, key: "1", developer: false, recorded: true },
  { to: "/knowledge", label: SCREENS_WORDS.knowledge, icon: FolderOpen, key: "2", developer: false, recorded: false },
  { to: "/settings", label: SCREENS_WORDS.settings, icon: Settings, key: "3", developer: false, recorded: true },
  { to: "/projects", label: SCREENS_WORDS.projects, icon: Folder, key: "4", developer: false, recorded: false },
  { to: "/activity", label: SCREENS_WORDS.activity, icon: History, key: "a", developer: false, recorded: false },
  { to: "/memory", label: SCREENS_WORDS.memory, icon: Brain, key: "m", developer: false, recorded: false },
  { to: "/observatory", label: SCREENS_WORDS.observatory, icon: Orbit, key: "5", developer: true, recorded: true },
  { to: "/lab", label: SCREENS_WORDS.lab, icon: FlaskConical, key: "6", developer: true, recorded: true },
  { to: "/certify", label: SCREENS_WORDS.certify, icon: ClipboardCheck, key: "7", developer: true, recorded: true },
  { to: "/review", label: SCREENS_WORDS.review, icon: ListChecks, key: "8", developer: true, recorded: true },
  { to: "/share", label: SCREENS_WORDS.share, icon: Share2, key: "9", developer: true, recorded: true },
  { to: "/corpus", label: SCREENS_WORDS.documents, icon: Library, key: "0", developer: true, recorded: true },
  { to: "/chat", label: SCREENS_WORDS.chat, icon: MessagesSquare, key: "c", developer: true, recorded: false },
] as const;

export const visibleScreens = (developerTools: boolean) =>
  screens.filter((s) => (developerTools || !s.developer) && (s.recorded || backend().mode === "live"));

export const screenNumber = (key: string) => {
  if (key === "0") return "10";
  return /\d/.test(key) ? `0${key}` : key.toUpperCase();
};
