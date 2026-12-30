import { ApiError } from "@/api/backend";
import { backend } from "@/api/backend-context";
import type { ProjectCollections } from "@/api/types";
import { finished } from "./project-files";
import { DEFAULT_PROJECT } from "./project";

export const EXAMPLE_NAME = "Example: a bike trip";
export const EXAMPLE_FILES = "Example files";
export const EXAMPLE_GOAL = "An invented project that Lumen made to show what it does.";

export const EXAMPLE_TEXTS: Record<string, string> = {
  "trip-plan.md": `# Spring bike trip

The group rides from the old mill to the lake and back. The trip is on Saturday 17 May.

## Times

- 08:30 Meet at the old mill and check the bikes.
- 09:00 Start. The way to the lake is 34 kilometres, mostly flat.
- 12:30 Lunch at the lake house. A table for 14 people is booked.
- 14:00 Ride back on the same path.
- 17:00 Arrive at the old mill.

If it rains in the morning, Mira decides by 07:00 whether the trip moves to the next day.
`,
  "costs.md": `# What the trip costs

Each person pays 26 euros. This covers lunch and the repair kit.

| What | Cost for the group |
| --- | --- |
| Lunch for 14 people | 308 euros |
| Repair kit | 56 euros |

A rented bike costs 18 euros more for the day. Rented bikes must be ordered by 9 May.

Whoever cancels by 10 May gets the full amount back. After that, lunch can no longer be refunded.
`,
  "message-from-the-lake-house.md": `# Message from the lake house

Hello Mira,

thank you for your booking on 17 May. We have a table for 12 people at 13:00. The kitchen is closed between 14:30 and 17:00.

Please tell us by 12 May how many guests want a meal without meat.

See you soon at the lake house
`,
};

const uploaded = (name: string) => `upload/${name}`;
const SHIPPED: Record<string, string> = {
  "upload/trip-plan.md": "4c5208f57e348bf9091472117ebf6335e42c93f184f493b811334b4bb47eb93c",
  "upload/costs.md": "91f8f22723c0ed87dfd2cd6c811b972751e84df449bd8e248ed8aa6caf98dd7f",
  "upload/message-from-the-lake-house.md": "296b6c991b41ef9ba516a0433779ef3e8eae3ba26759ec3b0de63958df6c9771",
};

export const EXAMPLE_QUESTIONS = [
  "When do we meet, and how much does each person pay?",
  "Do the plan and the message from the lake house agree about lunch?",
  "What has to be done by which date?",
];

const exampleCollection = ({ collections }: ProjectCollections) => collections.find((c) => c.display_name === EXAMPLE_FILES && c.access === "write");

export const isExample = (project: { id: string; goal: string }) => project.id !== DEFAULT_PROJECT && project.goal === EXAMPLE_GOAL;

export async function makeExample(signal: AbortSignal): Promise<string> {
  const api = backend();
  const project =
    (await api.projects()).find((p) => isExample(p) && p.status === "active") ??
    (await api.createProject(EXAMPLE_NAME, { goal: EXAMPLE_GOAL, llm_policy: "remote_allowed" }));
  const place = (exampleCollection(await api.projectCollections(project.id)) ?? (await api.createProjectCollection(project.id, EXAMPLE_FILES))).collection.id;
  const kept = new Set((await api.documents(place)).map((d) => d.uri));
  const missing = Object.entries(EXAMPLE_TEXTS).flatMap(([name, text]) => (kept.has(uploaded(name)) ? [] : [{ name, text }]));
  if (missing.length) {
    const job = await api.upload(place, missing);
    const failed = (await finished([job.id], signal)).find((job) => job.status !== "succeeded");
    if (failed) throw new ApiError(422, { detail: failed.message || "The example files could not be read." });
  }
  return project.id;
}

export async function removeExample(project: string, ownFilesToo: boolean): Promise<{ ownFiles: number }> {
  const api = backend();
  const collection = exampleCollection(await api.projectCollections(project))?.collection.id;
  if (collection) {
    const ownFiles = (await api.documents(collection)).filter((d) => SHIPPED[d.uri] !== d.content_hash).length;
    if (ownFiles && !ownFilesToo) return { ownFiles };
    await api.deleteCollection(collection);
  }
  await api.deleteProject(project);
  return { ownFiles: 0 };
}
