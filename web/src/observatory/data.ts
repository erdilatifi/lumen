import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { backend } from "@/api/backend-context";
import { keys } from "@/api/queries";
import { decodeProjection } from "@/lib/projection";
import { useApp } from "@/state/app";
import type { Palette } from "./model";
import { readPalette } from "./palette";

export function useProjection(indexId: string | undefined, method?: string) {
  const meta = useQuery({
    queryKey: ["projection-meta", indexId, method],
    queryFn: () => backend().projectionMeta(indexId!, method),
    enabled: !!indexId,
    staleTime: Infinity,
  });
  const buffer = useQuery({
    queryKey: keys.projection(indexId ?? "", meta.data?.method),
    queryFn: async () => decodeProjection(await backend().projection(indexId!, meta.data!.method), meta.data!.bounds),
    enabled: !!indexId && !!meta.data,
    staleTime: Infinity,
  });
  return { meta, buffer };
}

export function usePalette(clusters: number) {
  const theme = useApp((s) => s.theme);
  const [palette, setPalette] = useState<Palette | null>(null);
  useEffect(() => {
    const frame = requestAnimationFrame(() => setPalette(readPalette(clusters)));
    return () => cancelAnimationFrame(frame);
  }, [theme, clusters]);
  return palette;
}
