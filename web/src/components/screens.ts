import { ClipboardCheck, FlaskConical, Library, ListChecks, MessageSquareText, Orbit, Settings, Share2 } from "lucide-react";

export const screens = [
  { to: "/", label: "Ask", icon: MessageSquareText, key: "1", developer: false },
  { to: "/observatory", label: "Observatory", icon: Orbit, key: "2", developer: true },
  { to: "/lab", label: "Lab", icon: FlaskConical, key: "3", developer: true },
  { to: "/corpus", label: "Corpus", icon: Library, key: "4", developer: false },
  { to: "/settings", label: "Settings", icon: Settings, key: "5", developer: false },
  { to: "/certify", label: "Certify", icon: ClipboardCheck, key: "6", developer: true },
  { to: "/review", label: "Review", icon: ListChecks, key: "7", developer: true },
  { to: "/share", label: "Share", icon: Share2, key: "8", developer: true },
] as const;

export const visibleScreens = (developerTools: boolean) => screens.filter((s) => developerTools || !s.developer);
