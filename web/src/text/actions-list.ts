export const ACTIONS_LIST_TEXT = {
  now: "Now",
  after: "After",
  exactContent: "Exact content",
  thisQuestionHasExpired: "This question has expired. Only No can be given.",
  theFileChangedAfter: "The file changed after this action. Undoing replaces what is there now.",
  thereNow: "There now",
  wouldBeRestored: "Would be restored",
  undoAnyway: "Undo anyway",
  keepTheFile: "Keep the file",
  undo: "Undo",
  actions: "Actions",
  toSayYesOr: "To say yes or to undo, this browser needs a key. Run",
  onTheComputerThe: "on the computer the server runs on and enter the key here. No needs none.",
  notText: (size: number, sha: string) => `Not text: ${size} bytes, SHA-256 ${sha}`,
  askedBy: (who: string) => `, asked by ${who}`,
  lineEndings: (first: string, was: string, second: string, will: string) => `Line endings differ. ${first}: ${was}. ${second}: ${will}.`,
};

export const ACTIONS_LIST_WORDS = {
  notAllowedYet: "Not allowed yet",
  anEarlierYesHas: "An earlier yes has expired",
  textFromOutsideWas: "Text from outside was read in this task",
  anEarlierTryMay: "An earlier try may or may not have happened",
  thisIsAlwaysAsked: "This is always asked",
  nobodyHasSaidHow: "Nobody has said how risky this tool is",
  thereNow: "There now",
  wouldBeRestored: "Would be restored",
};
