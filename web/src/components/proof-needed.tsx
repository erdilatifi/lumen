import { KeyForm } from "@/components/key-prompt";
import { PROOF_NEEDED } from "@/text/repository";

export function ProofNeeded() {
  return (
    <div className="space-y-2">
      <p className="text-xs text-muted">
        {PROOF_NEEDED.before} <code className="font-mono">{PROOF_NEEDED.command}</code> {PROOF_NEEDED.after}
      </p>
      <KeyForm />
    </div>
  );
}
