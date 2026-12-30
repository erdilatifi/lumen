export const THREADS_WORDS = {
  uniformFloatUpaperVarying: (v1: string | number) => `
uniform float uPaper;
varying float vAlpha;
varying vec3 vTint;
${v1}
void main() {
  float d = length(gl_PointCoord - 0.5);
  float a = (1.0 - smoothstep(0.3, 0.5, d)) * vAlpha;
  if (a < 0.004) discard;
  gl_FragColor = ink(vTint, a, uPaper);
}`,
};
