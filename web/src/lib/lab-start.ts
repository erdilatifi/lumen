import { LAB_START_WORDS } from "@/text/lab-start";

export function labStart(collection: string, evalSets: { name: string }[]) {
  const set = evalSets[0]?.name ?? "first";
  const stage1 = LAB_START_WORDS.uvRunLumenLab(collection, set);
  return evalSets.length ? [stage1] : [LAB_START_WORDS.uvRunLumenLab2(collection, set), stage1];
}
