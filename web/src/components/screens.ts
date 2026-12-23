import { ClipboardCheck, FlaskConical, House, Library, ListChecks, MessageSquareText, MessagesSquare, Orbit, Settings, Share2 } from "lucide-react";
import { backend } from "@/api/backend-context";

export const screens = [
  { to: "/", label: "Home", icon: House, key: "0", developer: false },
  { to: "/ask", label: "Ask", icon: MessageSquareText, key: "1", developer: false },
  { to: "/corpus", label: "Documents", icon: Library, key: "2", developer: false },
  { to: "/settings", label: "Settings", icon: Settings, key: "3", developer: false },
  { to: "/observatory", label: "Observatory", icon: Orbit, key: "4", developer: true },
  { to: "/lab", label: "Lab", icon: FlaskConical, key: "5", developer: true },
  { to: "/certify", label: "Certify", icon: ClipboardCheck, key: "6", developer: true },
  { to: "/review", label: "Review", icon: ListChecks, key: "7", developer: true },
  { to: "/share", label: "Share", icon: Share2, key: "8", developer: true },
  { to: "/chat", label: "Chat", icon: MessagesSquare, key: "9", developer: true },
] as const;

export const visibleScreens = (developerTools: boolean) => screens.filter((s) => (developerTools || !s.developer) && (s.to !== "/" || backend().mode === "live"));
