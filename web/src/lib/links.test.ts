import { describe, expect, it } from "vitest";
import { linkPieces, liveUrls } from "./links";

describe("link policy", () => {
  const live = liveUrls(["See https://docs.example.com/guide for details."]);

  it("collects urls from cited spans without trailing punctuation", () => {
    expect([...live]).toEqual(["https://docs.example.com/guide"]);
  });

  it("makes a url live only when a cited span holds it verbatim", () => {
    const pieces = linkPieces("Read https://docs.example.com/guide, not https://evil.example/x?k=1.", live);
    expect(pieces).toEqual([
      { text: "Read " },
      { text: "https://docs.example.com/guide", url: "https://docs.example.com/guide", live: true },
      { text: ", not " },
      { text: "https://evil.example/x?k=1", url: "https://evil.example/x?k=1", live: false },
      { text: "." },
    ]);
  });

  it("leaves text without urls whole", () => {
    expect(linkPieces("no links here", live)).toEqual([{ text: "no links here" }]);
  });
});
