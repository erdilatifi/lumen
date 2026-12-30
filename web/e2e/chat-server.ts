import { spawn, type ChildProcess } from "node:child_process";
import { readFile } from "node:fs/promises";
import { createServer, type IncomingMessage, type Server, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { extname, join, normalize, resolve as absolute } from "node:path";
import { LIVE_BUILD } from "./local-server";

const LUMEN = process.env.LUMEN_BIN;
export const realServer = LUMEN !== undefined;

export interface ChatServer {
  url: string;
  start: () => Promise<void>;
  crash: () => Promise<void>;
}

interface Message {
  id: string;
  parent_id: string | null;
  conversation_id: string;
  role: "user" | "assistant";
  status: "done" | "streaming" | "stopped";
  answer_kind: string | null;
  parts: { type: string; version: number; text?: string; label?: string }[];
  trace_ids: string[];
  created_at: number;
}

interface Conversation {
  id: string;
  project_id: string;
  title: string;
  status: string;
  created_at: number;
  updated_at: number;
}

interface Asked {
  query: string;
  conversation_id: string;
  parent_id?: string | null;
}

const WORD_MS = 60;
const TYPES: Record<string, string> = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".woff2": "font/woff2" };
const COLLECTION = { id: "docs", name: "docs", llm_policy: "local_only", document_count: 1, default_index_id: "i", created_at: 1, read_groups: [] };
const SOURCE_TEXT = "Beans grow best in warm soil.";
const TRACE = {
  id: "trace", collection_id: "docs", index_id: "i", kind: "answer", origin: "api", query: "", answer: "", abstained: false, created_at: 1, timings: { total_ms: 5 },
  hits: [{ chunk: { id: "k", document_id: "d", heading_path: ["Garden"], start: 0, end: 29 }, document_uri: "garden.md", score: 0.9 }],
  sources: [{ tag: "S1", document_id: "d", chunk_ids: ["k"], text: SOURCE_TEXT, score: 0.9, start: 0, end: 29, tokens: 6 }],
  claims: [],
};

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

class StandIn implements ChatServer {
  url = "";
  private server: Server | undefined;
  private port = 0;
  private next = 0;
  private conversations: Conversation[] = [];
  private messages: Message[] = [];
  private jobs: Record<string, unknown>[] = [];

  async start() {
    this.messages.filter((m) => m.status === "streaming").forEach((m) => (m.status = "stopped"));
    this.server = createServer((request, response) => void this.answer(request, response).catch(() => response.destroy()));
    await new Promise<void>((resolve) => this.server!.listen(this.port, "127.0.0.1", resolve));
    this.port = (this.server.address() as AddressInfo).port;
    this.url = `http://127.0.0.1:${this.port}`;
  }

  async crash() {
    const closed = new Promise((resolve) => this.server!.close(resolve));
    this.server!.closeAllConnections();
    await closed;
  }

  private id = () => `id${++this.next}`;

  private add(over: Partial<Message> & Pick<Message, "conversation_id" | "role">): Message {
    const message: Message = { id: this.id(), parent_id: null, status: "done", answer_kind: null, parts: [], trace_ids: [], created_at: Date.now(), ...over };
    this.messages.push(message);
    this.conversations.find((c) => c.id === message.conversation_id)!.updated_at = Date.now();
    return message;
  }

  private async query(asked: Asked, response: ServerResponse) {
    const own = this.messages.filter((m) => m.conversation_id === asked.conversation_id);
    const parent = own.find((m) => m.id === asked.parent_id);
    const question =
      parent?.role === "user" && parent.parts[0]?.text === asked.query
        ? parent
        : this.add({ conversation_id: asked.conversation_id, role: "user", parent_id: (asked.parent_id ?? own.at(-1)?.id) || null, parts: [{ type: "text", version: 1, text: asked.query }] });
    const answer = this.add({ conversation_id: asked.conversation_id, role: "assistant", parent_id: question.id, status: "streaming" });
    const send = (event: unknown) => response.write(`data: ${JSON.stringify(event)}\n\n`);
    response.writeHead(200, { "content-type": "text/event-stream" });
    send({ type: "started", mode: "auto", conversation_id: asked.conversation_id, question_id: question.id, message_id: answer.id });
    const attempt = this.messages.filter((m) => m.parent_id === question.id).length;
    const long = asked.query.includes("long");
    const words = long ? Array.from({ length: 200 }, (_, i) => `word${i} `) : `Answer ${attempt} to ${asked.query} [S1]`.split(/(?<= )/);
    let text = "";
    for (const word of words) {
      if (response.destroyed) break;
      text += word;
      answer.parts = [{ type: "text", version: 1, text }];
      send({ type: "token", text: word });
      await wait(WORD_MS);
    }
    if (response.destroyed) {
      if (this.server?.listening) answer.status = "stopped";
      return;
    }
    Object.assign(answer, { status: "done", answer_kind: "checked", trace_ids: ["trace"] });
    send({ type: "sections", basis: "checked", sections: [{ label: "checked", text }] });
    send({ type: "done", trace_id: "trace", answer: text, verified_answer: text, status: "verified", abstained: false, confidence: 1, coverage: 1, generator: "stand-in", timings: TRACE.timings });
    response.end();
  }

  private async answer(request: IncomingMessage, response: ServerResponse) {
    const url = new URL(request.url ?? "/", this.url);
    const method = request.method ?? "GET";
    const chunks: Buffer[] = [];
    for await (const chunk of request) chunks.push(chunk as Buffer);
    const body = chunks.length ? JSON.parse(Buffer.concat(chunks).toString()) : {};
    const json = (value: unknown, status = 200) => {
      response.writeHead(status, { "content-type": "application/json" });
      response.end(status === 204 ? undefined : JSON.stringify(value));
    };
    if (url.pathname === "/health") return json({});
    if (!url.pathname.startsWith("/v1/")) return this.file(url.pathname, response);
    const [, , kind, id, part] = url.pathname.split("/");
    if (kind === "query") return this.query(body, response);
    if (kind === "conversations") return this.conversation(method, id, part, body, url, json);
    if (kind === "projects" && part === "collections") return json({ collections: [{ collection: COLLECTION, display_name: "docs", access: "write", llm_policy: "local_only" }], hidden: 0 });
    if (kind === "projects") return json({ id, name: "My work" });
    if (kind === "collections" && part === "upload") {
      const job = { id: this.id(), kind: "ingest", status: "succeeded", progress: 1, created_at: 1, updated_at: 1 };
      this.jobs.push(job);
      return json(job, 202);
    }
    if (kind === "jobs" && id) {
      const job = this.jobs.find((known) => known.id === id);
      return job ? json(job) : json({ title: "Not Found", status: 404 }, 404);
    }
    const fixed: Record<string, unknown> = { collections: id ? [] : [COLLECTION], jobs: this.jobs, traces: id ? TRACE : [] };
    return kind && kind in fixed ? json(fixed[kind]) : json({ title: "Not Found", status: 404 }, 404);
  }

  private conversation(method: string, id: string | undefined, part: string | undefined, body: Partial<Conversation>, url: URL, json: (value: unknown, status?: number) => void) {
    const now = Date.now();
    if (!id && method === "POST") {
      const created = { id: this.id(), project_id: body.project_id ?? "default", title: body.title ?? "", status: "active", created_at: now, updated_at: now };
      this.conversations.push(created);
      return json(created, 201);
    }
    if (!id) {
      const title = (url.searchParams.get("q") ?? "").toLowerCase();
      return json(this.conversations.filter((c) => c.title.toLowerCase().includes(title)).sort((a, b) => b.updated_at - a.updated_at));
    }
    const found = this.conversations.find((c) => c.id === id);
    if (!found) return json({ title: "Not Found", status: 404 }, 404);
    if (part === "messages") return json(this.messages.filter((m) => m.conversation_id === id));
    if (part === "agent-tasks") return json([]);
    if (method === "DELETE") {
      this.conversations = this.conversations.filter((c) => c !== found);
      return json(null, 204);
    }
    if (method === "PATCH") Object.assign(found, body, { updated_at: now });
    return json(found);
  }

  private async file(path: string, response: ServerResponse) {
    const name = extname(path) ? normalize(path) : "/index.html";
    const content = await readFile(join(LIVE_BUILD, name)).catch(() => undefined);
    response.writeHead(content ? 200 : 404, { "content-type": TYPES[extname(name)] ?? "application/octet-stream" });
    response.end(content);
  }
}

class RealLumen implements ChatServer {
  url = "";
  private process: ChildProcess | undefined;

  constructor(
    private readonly program: string,
    private readonly dataDir: string,
    private readonly port: number,
  ) {}

  async start() {
    this.url = `http://127.0.0.1:${this.port}`;
    this.process = spawn(this.program, ["serve", "--port", String(this.port), "--data-dir", this.dataDir], {
      stdio: "ignore",
      env: { ...process.env, LUMEN_WEB_DIR: absolute(LIVE_BUILD) },
    });
    for (let tries = 0; tries < 200; tries++) {
      if (await fetch(`${this.url}/health`).then((r) => r.ok, () => false)) return;
      await wait(100);
    }
    throw new Error("Lumen did not start");
  }

  async crash() {
    const gone = new Promise((resolve) => this.process!.once("exit", resolve));
    this.process!.kill("SIGKILL");
    await gone;
  }
}

export const chatServer = (dataDir: string, port: number): ChatServer => (LUMEN ? new RealLumen(LUMEN, dataDir, port) : new StandIn());
