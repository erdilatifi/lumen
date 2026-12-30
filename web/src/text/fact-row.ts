export const FACT_ROW_TEXT = {
  text: "Text",
  kind: "Kind",
  countsIn: "Counts in",
  everywhere: "Everywhere",
  newTextCountsAs: "New text counts as confirmed by you. The old text is not kept.",
  save: "Save",
  cancel: "Cancel",
  confirm: "Confirm",
  useAgain: "Use again",
  change: "Change",
  forget: "Forget",
  forgetThis: "Forget this?",
  itIsSoShort: "It is so short that its words are only taken out of the message it came from.",
  itsWordsAreTaken: "Its words are taken out of the chats of whoever saved it.",
  keepIt: "Keep it",
  changeNamed: (name: string) => `Change: ${name}`,
  confirmNamed: (name: string) => `Confirm: ${name}`,
  againNamed: (name: string) => `Use again: ${name}`,
  forgetNamed: (name: string) => `Forget: ${name}`,
  removedForGood: (words: string) => `It is removed for good, together with what it replaced. ${words} Documents, saved results, answers asked outside a chat and backups made before now still hold them.`,
};

export const FACT_ROW_WORDS = {
  staysOnThisComputer: "Stays on this computer",
};
