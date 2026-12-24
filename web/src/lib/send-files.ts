import { backend } from "@/api/backend-context";
import { isBinary, planUpload, relativeName, toBase64 } from "./upload";

interface Named {
  file: File;
  name: string;
  size: number;
}

export async function sendFiles(collection: string, pipeline: string | undefined, files: File[]) {
  const plan = planUpload(files.map((file): Named => ({ file, name: relativeName(file), size: file.size })));
  const jobs: string[] = [];
  for (const batch of plan.batches) {
    const payload = await Promise.all(
      batch.map(async (f) => (isBinary(f.name) ? { name: f.name, base64: toBase64(await f.file.arrayBuffer()) } : { name: f.name, text: await f.file.text() })),
    );
    jobs.push((await backend().upload(collection, payload, pipeline)).id);
  }
  return { jobs, names: plan.batches.flat().map((f) => f.name), unsupported: plan.unsupported, tooLarge: plan.tooLarge };
}
