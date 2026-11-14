export const seedOf = (i: number) => {
  const h = Math.sin((i + 1) * 12.9898) * 43758.5453;
  return h - Math.floor(h);
};
