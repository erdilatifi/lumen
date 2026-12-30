import type { FileUse } from "@/api/types";

export const STARTER_FILES = {
  title: "Files",
  hints: {
    required: "",
    several: "Choose at least two.",
    optional: "Choose the ones to use. Without a choice, Lumen looks for fitting passages in all of them.",
    links: "",
  } satisfies Record<FileUse, string>,
  none: "This project has no files yet.",
  lookedIn: (files: number) => `Lumen looks in ${files === 1 ? "the one file" : `all ${files} files`} of this project.`,
  add: "Add files",
  toAdd: "Files to add",
};

export const STARTER_FORM = {
  notAnAddress: (text: string) => `“${text}” is not a web address. Addresses start with https://.`,
  tooManyPages: (most: number) => `Lumen reads at most ${most} pages at once.`,
  readingPages: "Reading the pages…",
  writing: "Writing… This can take a minute.",
  unread: (pages: number) => (pages === 1 ? "One page could not be read." : `${pages} pages could not be read.`),
  home: "Home",
  needs: "What Lumen needs to know",
  example: (text: string) => `For example: ${text}`,
  optional: "(not needed)",
  links: "Which web pages should be read?",
  linkExample: "https://example.org/article",
  linkHint: "One address on each line. Lumen does not search the web itself yet, so it reads only the pages you name. They are kept with your files.",
  project: "Project",
  stop: "Stop",
  start: "Start",
  readingFiles: "Reading your files…",
};
