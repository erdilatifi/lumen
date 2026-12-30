export const USED_MEMORIES = {
  list: "Memories used",
  gone: (memories: number) => (memories === 1 ? "1 of them is no longer kept." : `${memories} of them are no longer kept.`),
  used: (memories: number) => `Used ${memories === 1 ? "1 memory" : `${memories} memories`}`,
};

export const MESSAGE_SOURCES = {
  none: "No sources were used.",
  list: "Sources",
};

export const COPY = {
  copy: "Copy",
  copied: "Copied",
  failed: "Could not copy",
};
