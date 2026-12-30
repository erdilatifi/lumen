export const FACTS_WORDS = {
  wayOfWorking: "Way of working",
  anImport: "An import",
  inUse: "In use",
  noLongerUsed: "No longer used",
  outOfDate: "Out of date",
  inMemory: (v1: string | number, v2: string | number) => `${v1} in memory${v2}`,
  thisIsNoLonger: "This is no longer in memory. Load the page again.",
  lumenAlreadyHasAnother: "Lumen already has another entry that says this.",
  thisMustStayOn: "This must stay on this computer. The change would allow it to leave, so it was not saved.",
  thisCannotBeChanged: "This cannot be changed like that now. Load the page again to see how it is kept.",
};
