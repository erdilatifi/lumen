export const LAB_START_WORDS = {
  uvRunLumenLab: (v1: string | number, v2: string | number) => `uv run lumen-lab stage1 --collection ${v1} --eval-set ${v2} --name baseline`,
  uvRunLumenLab2: (v1: string | number, v2: string | number) => `uv run lumen-lab testset --collection ${v1} --name ${v2}`,
};
