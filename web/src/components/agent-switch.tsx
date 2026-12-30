import { useAgentSettings, useSwitchAgent } from "@/api/agent";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";
import { ErrorNote } from "@/components/ui/misc";
import { Switch } from "@/components/ui/switch";

export function AgentSwitch() {
  const settings = useAgentSettings();
  const change = useSwitchAgent();
  return (
    <Card>
      <CardHeader>
        <CardTitle>Agent tasks</CardTitle>
      </CardHeader>
      <CardBody className="space-y-2 text-sm">
        <label className="flex items-center justify-between gap-3">
          <span className="text-muted">Let people start tasks that use tools</span>
          <Switch checked={settings.data?.enabled ?? false} disabled={!settings.data || change.isPending} onCheckedChange={(on) => change.mutate(on)} />
        </label>
        <p className="text-xs text-muted">Off until you switch it on. A task asks before it changes anything.</p>
        <ErrorNote error={settings.error ?? change.error} />
      </CardBody>
    </Card>
  );
}
