import { useMutation, useQueryClient } from "@tanstack/react-query";
import { FolderUp, Upload } from "lucide-react";
import { useRef, useState, type DragEvent } from "react";
import { backend } from "@/api/backend-context";
import { keys } from "@/api/queries";
import { ErrorNote } from "@/components/ui/misc";
import { isBinary, planUpload, relativeName, toBase64 } from "@/lib/upload";
import { cn } from "@/lib/utils";

interface Named {
  file: File;
  name: string;
  size: number;
}

async function send(collection: string, pipeline: string | undefined, files: File[]) {
  const plan = planUpload(files.map((file): Named => ({ file, name: relativeName(file), size: file.size })));
  for (const batch of plan.batches) {
    const payload = await Promise.all(
      batch.map(async (f) => (isBinary(f.name) ? { name: f.name, base64: toBase64(await f.file.arrayBuffer()) } : { name: f.name, text: await f.file.text() })),
    );
    await backend().upload(collection, payload, pipeline);
  }
  return { files: plan.batches.flat().length, unsupported: plan.unsupported, tooLarge: plan.tooLarge };
}

export function UploadDrop({ collection, pipeline }: { collection: string; pipeline?: string }) {
  const client = useQueryClient();
  const [over, setOver] = useState(false);
  const files = useRef<HTMLInputElement>(null);
  const folder = useRef<HTMLInputElement>(null);
  const upload = useMutation({
    mutationFn: (picked: File[]) => send(collection, pipeline, picked),
    onSettled: () => client.invalidateQueries({ queryKey: keys.jobs }),
  });
  const pick = (list: FileList | null) => list && list.length > 0 && upload.mutate(Array.from(list));
  const drop = (e: DragEvent) => {
    e.preventDefault();
    setOver(false);
    pick(e.dataTransfer.files);
  };
  const result = upload.data;
  return (
    <div className="space-y-2">
      <div
        onDragOver={(e) => {
          e.preventDefault();
          setOver(true);
        }}
        onDragLeave={() => setOver(false)}
        onDrop={drop}
        className={cn(
          "brackets grid place-items-center gap-2 rounded-sm border border-dashed border-line-strong px-4 py-8 text-center transition-colors",
          over && "border-accent bg-raised",
        )}
      >
        <Upload className="size-5 text-muted" />
        <p className="text-sm">{upload.isPending ? "Reading and uploading…" : "Drop documents here"}</p>
        <p className="label-mono">pdf · word up to 32 MB · markdown · html · text · code up to 1 MB</p>
        <div className="mt-1 flex gap-2">
          <button type="button" onClick={() => files.current?.click()} className="label-mono rounded-sm border border-line px-2.5 py-1.5 hover:border-line-strong hover:text-fg">
            <Upload className="mr-1 inline size-3" /> Files
          </button>
          <button type="button" onClick={() => folder.current?.click()} className="label-mono rounded-sm border border-line px-2.5 py-1.5 hover:border-line-strong hover:text-fg">
            <FolderUp className="mr-1 inline size-3" /> Folder
          </button>
        </div>
        <input ref={files} type="file" multiple hidden onChange={(e) => pick(e.target.files)} />
        <input ref={folder} type="file" multiple hidden {...{ webkitdirectory: "" }} onChange={(e) => pick(e.target.files)} />
      </div>
      {result && (
        <p className="text-xs text-muted">
          {result.files ? `Uploaded ${result.files} file${result.files === 1 ? "" : "s"}; follow the progress in the list.` : "Nothing to upload."}
          {result.unsupported > 0 && ` Skipped ${result.unsupported} unsupported (images, Office files, binaries).`}
          {result.tooLarge > 0 && ` Skipped ${result.tooLarge} over the size limit.`}
        </p>
      )}
      <ErrorNote error={upload.error} />
    </div>
  );
}
