export function labStart(collection: string, evalSets: { name: string }[]) {
  const set = evalSets[0]?.name ?? "first";
  const stage1 = `uv run lumen-lab stage1 --collection ${collection} --eval-set ${set} --name baseline`;
  return evalSets.length ? [stage1] : [`uv run lumen-lab testset --collection ${collection} --name ${set}`, stage1];
}
