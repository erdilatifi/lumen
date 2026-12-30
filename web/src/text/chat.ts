export const CHAT_WORDS = {
  fromTheAiModel: "From the AI model, not checked",
  checkedAgainstYourFiles: "Checked against your files when it was written",
  lumenFoundNoAnswer: "Lumen found no answer to this in your files.",
  lumenFoundNoAnswer2: (v1: string | number) => `Lumen found no answer, but it could not search ${v1}. The answer may be there.`,
  lumenCouldNotSearch: (v1: string | number) => `Lumen could not search ${v1}. There may be more about this in there.`,
  twoFilesDisagree: (v1: string | number, v2: string | number) => `Two files disagree.\n${v1}\n${v2}`,
  thisRestsOnlyOn: (v1: string | number) => `This rests only on files from others:\n${v1}`,
};
