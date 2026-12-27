import { MutationCache, QueryCache, QueryClient } from "@tanstack/react-query";
import { flagMissingKey } from "./missing-key";

export const createClient = () =>
  new QueryClient({
    queryCache: new QueryCache({ onError: flagMissingKey }),
    mutationCache: new MutationCache({ onError: flagMissingKey }),
    defaultOptions: {
      queries: { networkMode: "always", refetchOnReconnect: true, staleTime: 30_000, retry: 1, refetchOnWindowFocus: false },
      mutations: { networkMode: "always" },
    },
  });
