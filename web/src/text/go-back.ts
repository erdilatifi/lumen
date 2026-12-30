export const GO_BACK = {
  title: (version: string) => `Go back to Lumen ${version}`,
  kept: (saved: string) =>
    `Lumen kept the version from before the last update and a copy of your data from ${saved}. What you did since then is not in that copy. Lumen first saves everything as it is now in a folder you choose, and asks once more before anything changes.`,
  go: "Go back",
};
