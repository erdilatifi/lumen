export const TITLE_LIMIT = 200;

export const titleFrom = (text: string) => {
  const first = text.split("\n").map((l) => l.replace(/^[#>*\-\s|]+/, "").replace(/\[S\d+\]/g, "").trim()).find(Boolean) ?? "";
  return Array.from(first).slice(0, 80).join("");
};
