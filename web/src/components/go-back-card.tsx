import { Undo2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardBody, CardHeader, CardTitle } from "@/components/ui/card";
import { GO_BACK } from "@/text/go-back";

export function GoBackCard({ open = (address: string) => window.location.assign(address) }: { open?: (address: string) => void }) {
  const earlier = window.lumenEarlierVersion;
  if (!earlier) return null;
  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2"><Undo2 className="size-4" /> {GO_BACK.title(earlier.version)}</CardTitle>
      </CardHeader>
      <CardBody className="space-y-3 text-sm">
        <p className="text-muted">{GO_BACK.kept(new Date(earlier.saved * 1000).toLocaleString())}</p>
        <Button variant="outline" onClick={() => open(earlier.goBack)}>{GO_BACK.go}</Button>
      </CardBody>
    </Card>
  );
}
