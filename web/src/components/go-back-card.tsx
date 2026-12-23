import { Undo2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";

export function GoBackCard({ open = (address: string) => window.location.assign(address) }: { open?: (address: string) => void }) {
  const earlier = window.lumenEarlierVersion;
  if (!earlier) return null;
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><Undo2 className="size-4" /> Go back to Lumen {earlier.version}</CardTitle>
      </CardHeader>
      <CardBody className="space-y-3 text-sm">
        <p className="text-muted">
          Lumen kept the version from before the last update and a copy of your data from {new Date(earlier.saved * 1000).toLocaleString()}.
          What you did since then is not in that copy. Lumen first saves everything as it is now in a folder you choose, and asks once more before anything changes.
        </p>
        <Button variant="outline" onClick={() => open(earlier.goBack)}>Go back</Button>
      </CardBody>
    </Card>
  );
}
