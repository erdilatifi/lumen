import { lazy, Suspense, type ComponentType, type LazyExoticComponent } from "react";
import { Skeleton } from "@/components/ui/misc";

const Observatory = lazy(() => import("@/screens/observatory"));
const Chat = lazy(() => import("@/screens/chat"));
const Lab = lazy(() => import("@/screens/lab"));
const Knowledge = lazy(() => import("@/screens/knowledge"));
const Corpus = lazy(() => import("@/screens/corpus"));
const Projects = lazy(() => import("@/screens/projects"));
const Project = lazy(() => import("@/screens/project"));
const Repository = lazy(() => import("@/screens/repository"));
const TaskReview = lazy(() => import("@/screens/task-review"));
const Activity = lazy(() => import("@/screens/activity"));
const Memory = lazy(() => import("@/screens/memory"));
const Settings = lazy(() => import("@/screens/settings"));
const Certify = lazy(() => import("@/screens/certify"));
const Review = lazy(() => import("@/screens/review"));
const Share = lazy(() => import("@/screens/share"));
const Help = lazy(() => import("@/screens/help"));
const Skills = lazy(() => import("@/screens/skills"));

function Deferred({ screen: Screen }: { screen: LazyExoticComponent<ComponentType> }) {
  return (
    <Suspense
      fallback={
        <div className="space-y-3 p-8">
          <Skeleton className="h-8 w-64" />
          <Skeleton className="h-72" />
        </div>
      }
    >
      <Screen />
    </Suspense>
  );
}

export const ObservatoryScreen = () => <Deferred screen={Observatory} />;
export const ChatScreen = () => <Deferred screen={Chat} />;
export const LabScreen = () => <Deferred screen={Lab} />;
export const KnowledgeScreen = () => <Deferred screen={Knowledge} />;
export const CorpusScreen = () => <Deferred screen={Corpus} />;
export const ProjectsScreen = () => <Deferred screen={Projects} />;
export const ProjectScreen = () => <Deferred screen={Project} />;
export const RepositoryScreen = () => <Deferred screen={Repository} />;
export const TaskReviewScreen = () => <Deferred screen={TaskReview} />;
export const ActivityScreen = () => <Deferred screen={Activity} />;
export const MemoryScreen = () => <Deferred screen={Memory} />;
export const SettingsScreen = () => <Deferred screen={Settings} />;
export const CertifyScreen = () => <Deferred screen={Certify} />;
export const ReviewScreen = () => <Deferred screen={Review} />;
export const ShareScreen = () => <Deferred screen={Share} />;
export const HelpScreen = () => <Deferred screen={Help} />;
export const SkillsScreen = () => <Deferred screen={Skills} />;
