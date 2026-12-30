export const MEMORY = {
  title: "Memory",
  caption: "What Lumen keeps about you and how you work. You decide what stays.",
  noRecording: "No memory in the recording",
  noRecordingWhy: "Memory is kept by the running app. Recorded examples have none.",
  rememberThis: "Remember this",
  example: "Our week starts on Monday",
  kind: "Kind",
  remember: "Remember",
  keptHere: "Kept on this computer. An answer uses it only when you tick Use memory.",
  known: (name: string, level: string, kind: string) => `Lumen already knows this: ${name} (${level}, ${kind})`,
  confirm: "Confirm it",
  find: "Find in memory",
  search: "Search",
  where: "Where it counts",
  anyProject: "Any project",
  everywhere: "Everywhere",
  howSure: "How sure",
  any: "Any",
  origin: "Where it came from",
  anywhere: "Anywhere",
  alsoOld: "Also show what is no longer used",
  remembered: "Remembered",
  saveCopy: "Save a copy",
  forgotten: (cleaned: boolean, answers: number) => {
    const later = cleaned ? "" : " Another program is using the data, so the last copy goes when Lumen is closed.";
    const used = answers === 0 ? "" : ` ${answers} ${answers === 1 ? "answer" : "answers"} used it and may still say it in other words.`;
    return `Forgotten.${later}${used}`;
  },
  noMatch: "Nothing matches.",
  noneInUse: "Nothing is in use now.",
  nothingYet: "Nothing yet. Tell Lumen something above.",
  more: (count: number) => `Show ${count} more`,
};
