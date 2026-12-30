export const UPLOAD = {
  working: "Reading and uploading…",
  drop: "Drop documents here",
  kinds: "pdf · word up to 32 MB · markdown · html · text · code up to 1 MB",
  files: "Files",
  folder: "Folder",
  uploaded: (files: number) => `Uploaded ${files} file${files === 1 ? "" : "s"}; follow the progress in the list.`,
  nothing: "Nothing to upload.",
  unsupported: (files: number) => `Skipped ${files} unsupported (images, Office files, binaries).`,
  tooLarge: (files: number) => `Skipped ${files} over the size limit.`,
};

export const UPLOAD_WORDS = {
  newOrChangedUnchanged: (v1: string | number, v2: string | number, v3: string | number, v4: string | number, v5: string | number, v6: string | number, v7: string | number) => `${v1} ${v2} · ${v3} new or changed · ${v4} unchanged${v5} · ${v6} s${v7}`,
};
