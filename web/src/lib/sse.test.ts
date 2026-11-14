import { describe, expect, it } from "vitest";
import { readSse } from "./sse";

function stream(chunks: string[]) {
  const encoder = new TextEncoder();
  return new ReadableStream<Uint8Array>({
    start(controller) {
      chunks.forEach((c) => controller.enqueue(encoder.encode(c)));
      controller.close();
    },
  });
}

async function collect<T>(gen: AsyncGenerator<T>) {
  const out: T[] = [];
  for await (const item of gen) out.push(item);
  return out;
}

describe("readSse", () => {
  it("joins events split across network chunks", async () => {
    const events = await collect(readSse<{ type: string; text?: string }>(stream(['data: {"type":"tok', 'en","text":"a"}\n\n', 'data: {"type":"done"}\n\n'])));
    expect(events).toEqual([{ type: "token", text: "a" }, { type: "done" }]);
  });

  it("accepts CRLF separators and ignores comments", async () => {
    const events = await collect(readSse<{ type: string }>(stream([": keep-alive\r\n\r\n", 'event: x\r\ndata: {"type":"done"}\r\n\r\n'])));
    expect(events).toEqual([{ type: "done" }]);
  });

  it("decodes multi-byte characters split between chunks", async () => {
    const bytes = new TextEncoder().encode('data: {"type":"token","text":"é"}\n\n');
    const cut = bytes.indexOf(0xc3) + 1;
    const body = new ReadableStream<Uint8Array>({
      start(c) {
        c.enqueue(bytes.slice(0, cut));
        c.enqueue(bytes.slice(cut));
        c.close();
      },
    });
    expect(await collect(readSse<{ text: string }>(body))).toEqual([{ type: "token", text: "é" }]);
  });
});
