import { useMutation, useQueryClient } from "@tanstack/react-query";
import { FolderUp, Upload } from "lucide-react";
import { useRef, useState, type DragEvent } from "react";
import { keys } from "@/api/queries";
import { ErrorNote } from "@/components/ui/misc";
import { sendFiles } from "@/lib/send-files";
import { cn } from "@/lib/utils";
import { UPLOAD } from "@/text/upload";

export function UploadDrop({ collection, pipeline }: { collection: string; pipeline?: string }) {
  const client = useQueryClient();
  const [over, setOver] = useState(false);
  const files = useRef<HTMLInputElement>(null);
  const folder = useRef<HTMLInputElement>(null);
  const upload = useMutation({
    mutationFn: (picked: File[]) => sendFiles(collection, pipeline, picked),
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
        <p className="text-sm">{upload.isPending ? UPLOAD.working : UPLOAD.drop}</p>
        <p className="label-mono">{UPLOAD.kinds}</p>
        <div className="mt-1 flex gap-2">
          <button type="button" onClick={() => files.current?.click()} className="label-mono rounded-sm border border-line px-2.5 py-1.5 hover:border-line-strong hover:text-fg">
            <Upload className="mr-1 inline size-3" /> {UPLOAD.files}
          </button>
          <button type="button" onClick={() => folder.current?.click()} className="label-mono rounded-sm border border-line px-2.5 py-1.5 hover:border-line-strong hover:text-fg">
            <FolderUp className="mr-1 inline size-3" /> {UPLOAD.folder}
          </button>
        </div>
        <input ref={files} type="file" multiple hidden onChange={(e) => pick(e.target.files)} />
        <input ref={folder} type="file" multiple hidden {...{ webkitdirectory: "" }} onChange={(e) => pick(e.target.files)} />
      </div>
      {result && (
        <p className="text-xs text-muted">
          {result.names.length ? UPLOAD.uploaded(result.names.length) : UPLOAD.nothing}
          {result.unsupported > 0 && ` ${UPLOAD.unsupported(result.unsupported)}`}
          {result.tooLarge > 0 && ` ${UPLOAD.tooLarge(result.tooLarge)}`}
        </p>
      )}
      <ErrorNote error={upload.error} />
    </div>
  );
}
