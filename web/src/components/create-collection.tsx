import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Plus } from "lucide-react";
import { useState } from "react";
import { backend } from "@/api/backend-context";
import { keys } from "@/api/queries";
import { Button } from "@/components/ui/button";
import { Input, Select } from "@/components/ui/input";
import { ErrorNote } from "@/components/ui/misc";
import { useApp } from "@/state/app";

export function CreateCollection() {
  const client = useQueryClient();
  const setCollection = useApp((s) => s.setCollection);
  const [name, setName] = useState("");
  const [policy, setPolicy] = useState("local_only");
  const create = useMutation({
    mutationFn: () => backend().createCollection(name.trim(), policy),
    onSuccess: (c) => {
      client.invalidateQueries({ queryKey: keys.collections });
      setCollection(c.name);
      setName("");
    },
  });
  return (
    <form
      className="flex flex-wrap items-end gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        if (name.trim()) create.mutate();
      }}
    >
      <label className="grid gap-1 text-xs text-muted">
        New collection
        <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="docs" className="w-44 font-mono" />
      </label>
      <label className="grid gap-1 text-xs text-muted">
        AI model use
        <Select value={policy} onChange={(e) => setPolicy(e.target.value)} className="w-52">
          <option value="local_only">this computer only</option>
          <option value="remote_allowed">online services allowed</option>
          <option value="no_llm">no AI writing</option>
        </Select>
      </label>
      <Button type="submit" variant="outline" disabled={!name.trim() || create.isPending}>
        <Plus /> Create
      </Button>
      <ErrorNote error={create.error} />
    </form>
  );
}
