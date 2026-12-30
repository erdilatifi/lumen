export const ERASE_PROJECT_TEXT = {
  collectionsUsedOnlyBy: "Collections used only by this project. Untick one to keep it.",
  collectionsThatStay: "Collections that stay",
  foldersLeftAlone: "Folders left alone",
  whatMayStillHold: "What may still hold the text",
  typeTheProjectName: "Type the project name to erase it",
  keepTheProject: "Keep the project",
  eraseForGood: "Erase for good",
  theProjectIsErased: "The project is erased.",
  theProjectIsNot: "The project is not fully erased yet.",
  sharedRecordsToWithdraw: "Shared records to withdraw",
  done: "Done",
  erase: "Erase",
  theTextOfThis: "The text of this project is removed for good. This cannot be undone.",
  close: "Close",
  deletedTextStillStored: "Deleted, text still stored",
  deletedProjects: "Deleted projects",
  eraseNamed: (name: string) => `Erase ${name}`,
};

export const ERASE_PROJECT_WORDS = {
  staysADeletedProject: (v1: string | number) => `${v1} stays: a deleted project that is not erased still uses it.`,
  staysAnotherProjectUses: (v1: string | number) => `${v1} stays: another project uses it.`,
  yourFilesInAre: (v1: string | number) => `Your files in ${v1} are not touched.`,
  sharedRecordCanBe: (v1: string | number) => `Shared record ${v1} can be withdrawn.`,
};
