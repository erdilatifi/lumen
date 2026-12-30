import { useAgentSettings, useSwitchAgent } from "@/api/agent";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";
import { ErrorNote } from "@/components/ui/misc";
import { Switch } from "@/components/ui/switch";
import { AGENT_SWITCH_TEXT } from "@/text/agent-switch";

export function AgentSwitch() {
  const settings = useAgentSettings();
  const change = useSwitchAgent();
  return (
    <Card>
      <CardHeader>
        <CardTitle>{AGENT_SWITCH_TEXT.agentTasks}</CardTitle>
      </CardHeader>
      <CardBody className="space-y-2 text-sm">
        <label className="flex items-center justify-between gap-3">
          <span className="text-muted">{AGENT_SWITCH_TEXT.letPeopleStartTasks}</span>
          <Switch checked={settings.data?.enabled ?? false} disabled={!settings.data || change.isPending} onCheckedChange={(on) => change.mutate(on)} />
        </label>
        <p className="text-xs text-muted">{AGENT_SWITCH_TEXT.offUntilYouSwitch}</p>
        <ErrorNote error={settings.error ?? change.error} />
      </CardBody>
    </Card>
  );
}
