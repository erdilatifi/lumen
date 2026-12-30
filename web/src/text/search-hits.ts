export const SEARCH_HITS_TEXT = {
  wordsOnly: (names: string) => `Searched only by word: ${names}`,
  notSearched: (names: string) => `Could not be searched: ${names}`,
};

export const SEARCH_HITS_WORDS = {
  theSearchDidNot: (v1: string | number, v2: string | number) => `The search did not work. ${v1}${v2}`,
  nothingFoundInYour: "Nothing found in your files, conversations and results.",
};
