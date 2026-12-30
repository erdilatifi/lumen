import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Archive } from "lucide-react";
import { useState, type FormEvent } from "react";
import { backend } from "@/api/backend-context";
import { HelpTopicLink } from "@/components/help-topic-link";
import { Button } from "@/components/ui/button";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { ErrorNote } from "@/components/ui/misc";
import { BACKUP } from "@/text/backup";

const QUERY = ["backup"] as const;

export function BackupCard() {
  const client = useQueryClient();
  const status = useQuery({ queryKey: QUERY, queryFn: () => backend().backupStatus() });
  const [exportTo, setExportTo] = useState<string | null>(null);
  const [from, setFrom] = useState("");
  const [confirming, setConfirming] = useState(false);
  const refresh = () => client.invalidateQueries({ queryKey: QUERY });
  const exportAll = useMutation({ mutationFn: (folder: string) => backend().exportAll(folder), onSuccess: refresh });
  const restore = useMutation({
    mutationFn: (folder: string) => backend().prepareRestore(folder),
    onSuccess: () => {
      setConfirming(false);
      return refresh();
    },
  });
  const cancel = useMutation({ mutationFn: () => backend().cancelRestore(), onSuccess: refresh });
  const data = status.data;
  if (!data) return status.error ? <ErrorNote error={status.error} /> : null;
  const target = (exportTo ?? data.daily_folder ?? "").trim();
  const source = from.trim();
  const choose = (folder: string) => {
    setFrom(folder);
    setConfirming(false);
  };
  const submitExport = (e: FormEvent) => {
    e.preventDefault();
    if (target) exportAll.mutate(target);
  };
  const submitRestore = (e: FormEvent) => {
    e.preventDefault();
    if (source) setConfirming(true);
  };
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><Archive className="size-4" /> {BACKUP.title}</CardTitle>
      </CardHeader>
      <CardBody className="space-y-4 text-sm">
        <p className="text-muted">
          {BACKUP.keys} <HelpTopicLink topic="backup">{BACKUP.how}</HelpTopicLink>
        </p>
        <form onSubmit={submitExport} className="flex gap-2">
          <Input aria-label={BACKUP.exportFolder} placeholder={BACKUP.folderPath} value={exportTo ?? data.daily_folder ?? ""} onChange={(e) => setExportTo(e.target.value)} />
          <Button type="submit" disabled={!target || exportAll.isPending}>{BACKUP.exportAll}</Button>
        </form>
        {exportAll.data && <p role="status" className="break-all text-xs">{BACKUP.savedTo(exportAll.data.path)}</p>}
        {data.restore_pending ? (
          <div role="status" className="space-y-2 border border-line-strong p-3">
            {data.restore_error && <p className="break-words">{BACKUP.failed(data.restore_error)}</p>}
            <p>{BACKUP.waiting}</p>
            <Button size="sm" variant="outline" onClick={() => cancel.mutate()} disabled={cancel.isPending}>{BACKUP.cancel}</Button>
          </div>
        ) : (
          <>
            <form onSubmit={submitRestore} className="flex gap-2">
              <Input aria-label={BACKUP.restoreFolder} placeholder={BACKUP.backupPath} value={from} onChange={(e) => choose(e.target.value)} />
              <Button type="submit" variant="outline" disabled={!source}>{BACKUP.restore}</Button>
            </form>
            {confirming && (
              <div className="space-y-2 border border-line-strong p-3">
                <p>{BACKUP.replace}</p>
                <div className="flex gap-2">
                  <Button size="sm" variant="danger" onClick={() => restore.mutate(source)} disabled={restore.isPending}>{BACKUP.replaceMine}</Button>
                  <Button size="sm" variant="ghost" onClick={() => setConfirming(false)}>{BACKUP.keep}</Button>
                </div>
              </div>
            )}
          </>
        )}
        {data.saved.length > 0 && (
          <div>
            <p className="label-mono">{BACKUP.daily}</p>
            <ul className="divide-y divide-line border border-line">
              {data.saved.map((folder) => (
                <li key={folder}>
                  <button type="button" className="w-full break-all px-3 py-1.5 text-left font-mono text-xs hover:bg-raised" onClick={() => choose(folder)}>{folder}</button>
                </li>
              ))}
            </ul>
          </div>
        )}
        {data.previous.length > 0 && (
          <div>
            <p className="label-mono">{BACKUP.previous}</p>
            <ul className="break-all font-mono text-xs text-faint">
              {data.previous.map((folder) => <li key={folder}>{folder}</li>)}
            </ul>
          </div>
        )}
        <ErrorNote error={exportAll.error ?? restore.error ?? cancel.error} />
      </CardBody>
    </Card>
  );
}
