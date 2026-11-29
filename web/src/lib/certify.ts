import type { Assignment } from "@/api/types";

export function firstOpen(assignment: Assignment): number {
  const index = assignment.items.findIndex((item) => !(item.id in assignment.labels.items));
  return index === -1 ? assignment.items.length : index;
}
