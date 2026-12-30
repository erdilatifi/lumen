import { docsLabel } from "./utils";
import { UPLOAD_WORDS } from "@/text/upload";

const SUPPORTED = new Set([
  "pdf", "docx", "md", "markdown", "mdx", "html", "htm", "txt", "rst", "adoc",
  "rs", "py", "ts", "tsx", "js", "jsx", "mjs", "go", "java", "c", "h", "cc", "cpp", "hpp", "toml", "yaml", "yml",
]);
const SKIP_DIRS = new Set(["target", "node_modules", "dist", "build", "vendor", "__pycache__", ".venv", ".git"]);

export const MAX_FILE_BYTES = 1024 * 1024;
export const MAX_BINARY_BYTES = 32 * 1024 * 1024;
export const MAX_BATCH_BYTES = 40 * 1024 * 1024;

interface Picked {
  name: string;
  size: number;
}

interface Plan<T extends Picked> {
  batches: T[][];
  unsupported: number;
  tooLarge: number;
}

export function toBase64(buffer: ArrayBuffer) {
  const bytes = new Uint8Array(buffer);
  let binary = "";
  for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(binary);
}

export function relativeName(file: { name: string; webkitRelativePath?: string }) {
  return file.webkitRelativePath || file.name;
}

export const isBinary = (name: string) => /\.(pdf|docx)$/i.test(name);

const limit = (name: string) => (isBinary(name) ? MAX_BINARY_BYTES : MAX_FILE_BYTES);

const sentBytes = (file: Picked) => (isBinary(file.name) ? Math.ceil(file.size / 3) * 4 : file.size);

function supported(name: string) {
  const parts = name.split("/");
  if (parts.slice(0, -1).some((p) => SKIP_DIRS.has(p) || p.startsWith("."))) return false;
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  return name.includes(".") && SUPPORTED.has(ext);
}

export function planUpload<T extends Picked>(files: T[]): Plan<T> {
  const plan: Plan<T> = { batches: [], unsupported: 0, tooLarge: 0 };
  let batch: T[] = [];
  let bytes = 0;
  for (const file of files) {
    if (!supported(file.name)) plan.unsupported++;
    else if (file.size > limit(file.name)) plan.tooLarge++;
    else {
      if (batch.length && bytes + sentBytes(file) > MAX_BATCH_BYTES) {
        plan.batches.push(batch);
        batch = [];
        bytes = 0;
      }
      batch.push(file);
      bytes += sentBytes(file);
    }
  }
  if (batch.length) plan.batches.push(batch);
  return plan;
}

interface IngestReport {
  documents: number;
  inserted: number;
  updated: number;
  unchanged: number;
  chunks: number;
  elapsed_ms: number;
  skipped?: string[];
}

export function jobSummary(message: string | null | undefined, detail = true) {
  if (!message?.startsWith("{")) return message ?? "";
  try {
    const r = JSON.parse(message) as IngestReport;
    const changed = r.inserted + r.updated;
    const skipped = r.skipped?.length ? ` · ${r.skipped.length} skipped` : "";
    return UPLOAD_WORDS.newOrChangedUnchanged(r.documents, docsLabel(r.documents), changed, r.unchanged, detail ? ` · ${r.chunks.toLocaleString()} chunks` : "", (r.elapsed_ms / 1000).toFixed(1), skipped);
  } catch {
    return message;
  }
}
