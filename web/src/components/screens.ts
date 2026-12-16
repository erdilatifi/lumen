import { ClipboardCheck, FlaskConical, Library, ListChecks, MessageSquareText, Orbit, Settings, Share2 } from "lucide-react";

export const screens = [
  { to: "/", label: "Ask", icon: MessageSquareText, key: "1" },
  { to: "/observatory", label: "Observatory", icon: Orbit, key: "2" },
  { to: "/lab", label: "Lab", icon: FlaskConical, key: "3" },
  { to: "/corpus", label: "Corpus", icon: Library, key: "4" },
  { to: "/settings", label: "Settings", icon: Settings, key: "5" },
  { to: "/certify", label: "Certify", icon: ClipboardCheck, key: "6" },
  { to: "/review", label: "Review", icon: ListChecks, key: "7" },
  { to: "/share", label: "Share", icon: Share2, key: "8" },
] as const;
