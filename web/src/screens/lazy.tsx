import { lazy, Suspense, type ComponentType, type LazyExoticComponent } from "react";
import { Skeleton } from "@/components/ui/misc";

const loaders = {
  observatory: () => import("@/screens/observatory"),
  lab: () => import("@/screens/lab"),
  corpus: () => import("@/screens/corpus"),
  settings: () => import("@/screens/settings"),
};

const Observatory = lazy(loaders.observatory);
const Lab = lazy(loaders.lab);
const Corpus = lazy(loaders.corpus);
const Settings = lazy(loaders.settings);

const warm = () => Object.values(loaders).forEach((load) => void load());
if (typeof window !== "undefined") {
  if ("requestIdleCallback" in window) window.requestIdleCallback(warm, { timeout: 2500 });
  else setTimeout(warm, 1200);
}

function Deferred({ screen: Screen }: { screen: LazyExoticComponent<ComponentType> }) {
  return (
    <Suspense
      fallback={
        <div className="space-y-3 p-4 sm:p-8">
          <Skeleton className="h-8 w-64 max-w-full" />
          <Skeleton className="h-72" />
        </div>
      }
    >
      <Screen />
    </Suspense>
  );
}

export const ObservatoryRoute = () => <Deferred screen={Observatory} />;
export const LabRoute = () => <Deferred screen={Lab} />;
export const CorpusRoute = () => <Deferred screen={Corpus} />;
export const SettingsRoute = () => <Deferred screen={Settings} />;
