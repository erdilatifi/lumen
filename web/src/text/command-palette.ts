export const COMMAND_PALETTE_TEXT = {
  commandPalette: "Command palette",
  searchFilesConversationsAnd: "Search files, conversations and results, or jump",
  searchOnlyInThis: "Search only in this project",
  noMatches: "No matches.",
  toggleTheme: "Toggle theme",
  replay: "replay",
  live: "live",
  jumpTo: (targets: string) => `Jump to ${targets}`,
  goKey: (key: string) => `g ${key}`,
  switchTo: (mode: string) => `Switch to ${mode} mode`,
};

export const COMMAND_PALETTE_WORDS = {
  recentTraces: "Recent traces",
  toggleThemeLightDark: "toggle theme light dark",
  switchReplayLiveMode: "switch replay live mode",
};
