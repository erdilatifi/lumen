import { useEffect, useState } from "react";

export const REST_AFTER_MS = 10_000;

const ACTIVITY = ["pointermove", "pointerdown", "wheel", "keydown", "focus"] as const;

export function useAwake(busy: boolean, picture: unknown): boolean {
  const [resting, setResting] = useState<{ picture: unknown } | null>(null);
  useEffect(() => {
    if (busy) return;
    const rest = () => setResting({ picture });
    let timer = setTimeout(rest, REST_AFTER_MS);
    const stir = () => {
      clearTimeout(timer);
      timer = setTimeout(rest, REST_AFTER_MS);
      setResting(null);
    };
    for (const event of ACTIVITY) window.addEventListener(event, stir, { passive: true });
    return () => {
      clearTimeout(timer);
      for (const event of ACTIVITY) window.removeEventListener(event, stir);
    };
  }, [busy, picture]);
  return busy || resting === null || resting.picture !== picture;
}
