import { readFile } from "node:fs/promises";
import { createServer, type IncomingMessage, type ServerResponse } from "node:http";
import type { AddressInfo } from "node:net";
import { extname, join, normalize } from "node:path";

export const LIVE_BUILD = "node_modules/.tmp/live-build";

const REPLAY = "public/replay";
const TYPES: Record<string, string> = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".woff2": "font/woff2" };

export type Route = (request: { method: string; path: string; query: URLSearchParams; body: unknown }) => { status?: number; json?: unknown; text?: string } | undefined;

async function readBody(request: IncomingMessage): Promise<unknown> {
  const parts: Buffer[] = [];
  for await (const part of request) parts.push(part as Buffer);
  return parts.length ? JSON.parse(Buffer.concat(parts).toString()) : undefined;
}

async function sendApp(path: string, response: ServerResponse) {
  const file = extname(path) ? normalize(path) : "index.html";
  const body = await readFile(join(LIVE_BUILD, file)).catch(() => null);
  if (!body) return response.writeHead(404).end();
  return response.writeHead(200, { "content-type": TYPES[extname(file)] ?? "application/octet-stream" }).end(body);
}

export async function startLocalServer(route: Route) {
  const manifest = JSON.parse(await readFile(join(REPLAY, "manifest.json"), "utf8"));
  const [collection] = manifest.collections;
  const requests: string[] = [];
  const recorded: Record<string, unknown> = {
    "GET /health": "ok",
    "GET /v1/collections": manifest.collections,
    "GET /v1/settings": manifest.settings,
    "GET /v1/traces": manifest.traces,
    "GET /v1/jobs": [],
    "GET /v1/keys": [],
    [`GET /v1/collections/${collection.id}/indexes`]: manifest.indexes[collection.id] ?? manifest.indexes[collection.name],
    [`GET /v1/collections/${collection.id}/documents`]: manifest.documents[collection.id] ?? manifest.documents[collection.name],
  };
  const server = createServer(async (request, response) => {
    const { pathname, searchParams } = new URL(request.url ?? "/", "http://127.0.0.1");
    const name = `${request.method} ${pathname}`;
    if (!pathname.startsWith("/v1/") && pathname !== "/health") return sendApp(pathname, response);
    requests.push(name);
    const projection = /^\/v1\/indexes\/([^/]+)\/projection(\/meta)?$/.exec(pathname);
    if (projection) {
      const file = `${projection[1]}.pca.${projection[2] ? "json" : "bin"}`;
      return response.writeHead(200).end(await readFile(join(REPLAY, "projections", file)));
    }
    const answer = route({ method: request.method ?? "GET", path: pathname, query: searchParams, body: await readBody(request) }) ?? (name in recorded ? { json: recorded[name] } : { status: 404, json: { title: "not found" } });
    if ("text" in answer && answer.text !== undefined) return response.writeHead(200, { "content-type": "text/event-stream" }).end(answer.text);
    response.writeHead(answer.status ?? 200, { "content-type": "application/json" });
    return response.end(answer.json === undefined ? undefined : JSON.stringify(answer.json));
  });
  await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));
  return {
    url: `http://127.0.0.1:${(server.address() as AddressInfo).port}`,
    requests,
    stop: () => {
      server.closeAllConnections();
      return new Promise((resolve) => server.close(resolve));
    },
  };
}
