import * as THREE from "three";

export function inkBlend(dark: boolean) {
  return dark
    ? { blending: THREE.AdditiveBlending }
    : {
        blending: THREE.CustomBlending,
        blendSrc: THREE.ZeroFactor,
        blendDst: THREE.SrcColorFactor,
        blendSrcAlpha: THREE.ZeroFactor,
        blendDstAlpha: THREE.OneFactor,
      };
}

export const inkFragment = `
vec4 ink(vec3 rgb, float a, float paper) {
  return paper > 0.5 ? vec4(mix(vec3(1.0), rgb, a), 1.0) : vec4(rgb, a);
}`;

export const shade = (channel: number, weight: number, dark: boolean) => (dark ? channel * weight : 1 - (1 - channel) * weight);
