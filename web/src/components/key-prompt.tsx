import { useQueryClient } from "@tanstack/react-query";
import { KeyRound } from "lucide-react";
import { useState, type FormEvent } from "react";
import { setApiKey, storedApiKey } from "@/api/backend-context";
import { Button } from "@/components/ui/button";
import { Card, CardBody } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { useApp } from "@/state/app";

export function KeyForm({ label = "Use key" }: { label?: string }) {
  const client = useQueryClient();
  const [key, setKey] = useState("");
  const submit = (e: FormEvent) => {
    e.preventDefault();
    setApiKey(key);
    setKey("");
    useApp.getState().setNeedsKey(false);
    void client.resetQueries();
  };
  return (
    <form onSubmit={submit} className="flex gap-2">
      <Input type="password" aria-label="API key" placeholder="lmn_…" autoComplete="off" value={key} onChange={(e) => setKey(e.target.value)} />
      <Button type="submit" disabled={!key.trim()}>{label}</Button>
    </form>
  );
}

export function KeyPrompt() {
  const needsKey = useApp((s) => s.needsKey);
  if (!needsKey) return null;
  const message = storedApiKey()
    ? "The server refused the API key saved in this browser. Enter another key."
    : "This server needs an API key. Enter a key made with lumen key create; it is kept in this browser only.";
  return (
    <div role="alert" className="mx-auto max-w-[1480px] px-6 pt-6">
      <Card>
        <CardBody className="space-y-3">
          <p className="flex items-center gap-2 text-sm"><KeyRound className="size-4" /> {message}</p>
          <KeyForm />
        </CardBody>
      </Card>
    </div>
  );
}
