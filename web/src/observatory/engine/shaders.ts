import * as THREE from "three";
import type { Palette, Rgb } from "../model";

export const ORBIT_SPIN = 0.16;

export const placement = `
uniform float uTime;
uniform float uClock;
uniform float uMotion;
uniform float uDensity;
uniform float uBreath;
uniform vec4 uPhaseA;
uniform vec4 uPhaseB;
uniform vec3 uProbe;
uniform float uScale;
attribute vec3 aOrbitA;
attribute vec3 aOrbitB;
attribute vec4 aRole;
attribute vec4 aVerdict;
attribute float aSeed;
attribute float aBorn;

const float ORBIT_SPIN = 0.16;

float stagger(float p, float r) {
  float from = clamp(r, 0.0, 1.0) * 0.55;
  return smoothstep(from, from + 0.45, p);
}

vec3 breathe(vec3 p, float seed) {
  float t = uTime * 0.35;
  vec3 n = vec3(
    sin(t + seed * 6.283 + p.y * 3.1),
    sin(t * 1.13 + seed * 12.1 + p.z * 2.7),
    sin(t * 0.87 + seed * 3.7 + p.x * 3.3)
  );
  float swell = 1.0 + 0.014 * sin(uTime * 0.55) * uMotion;
  return p * swell + n * uBreath * uMotion;
}

float pulled() {
  if (aRole.z < 0.0) return 0.0;
  return stagger(uPhaseA.w, aRole.z) * (1.0 - uPhaseB.w);
}

vec3 orbitPos() {
  vec3 o = mix(aOrbitA, aOrbitB, smoothstep(0.0, 1.0, uPhaseB.x));
  vec3 d = o - uProbe;
  float ang = uTime * ORBIT_SPIN * uMotion;
  float c = cos(ang);
  float s = sin(ang);
  return uProbe + vec3(d.x * c - d.z * s, d.y, d.x * s + d.z * c);
}

vec3 homePos() {
  vec3 home = breathe(position, aSeed);
  if (aBorn > 0.0) {
    float age = clamp((uTime - aBorn) / 2.6, 0.0, 1.0);
    float e = 1.0 - pow(1.0 - age, 3.0);
    vec3 dir = normalize(position + vec3(0.0001, 0.0002, 0.0003));
    float swirl = (1.0 - e) * 2.4;
    vec3 from = dir * (2.3 + aSeed * 0.7);
    from = vec3(from.x * cos(swirl) - from.z * sin(swirl), from.y, from.x * sin(swirl) + from.z * cos(swirl));
    home = mix(from, home, e);
  }
  return home * (1.0 - uPhaseB.w * 0.12);
}

vec3 placed() {
  return mix(homePos(), orbitPos(), pulled());
}

bool hidden() {
  bool member = aRole.z >= -0.5 || aVerdict.x > 0.5 || aBorn > 0.0;
  return !member && aSeed > uDensity;
}
`;

export const overlay = `
uniform vec3 uDense;
uniform vec3 uKeyword;
uniform vec3 uFused;
uniform vec3 uSupported;
uniform vec3 uPartial;
uniform vec3 uUnsupported;

vec3 verdictTone(float code) {
  return code < 1.5 ? uSupported : (code < 2.5 ? uPartial : uUnsupported);
}

void overlayHit(inout vec3 col, inout float a, inout float s) {
  float d = aRole.x >= 0.0 ? stagger(uPhaseA.y, aRole.x) : 0.0;
  float k = aRole.y >= 0.0 ? stagger(uPhaseA.z, aRole.y) : 0.0;
  float lit = max(d, k);
  vec3 prov = aRole.x >= 0.0 ? (aRole.y >= 0.0 ? mix(uDense, uFused, k) : uDense) : uKeyword;
  col = mix(col, prov, lit);
  a = mix(a, 1.0, lit);
  float flash = lit * (1.0 - lit) * 4.0;
  float f = pulled();
  float packed = aRole.w;
  s += lit * 0.9 + flash * 1.6 + f * (0.5 + packed * 1.1);
  if (aRole.z >= 0.0) a *= 1.0 - uPhaseB.y * (1.0 - packed) * 0.6;
  float ab = uPhaseB.w;
  col = mix(col, vec3(dot(col, vec3(0.3, 0.45, 0.25))), ab * 0.85);
  a *= 1.0 - ab * 0.55;
  if (aVerdict.x > 0.5) {
    float checking = step(aVerdict.y, uClock);
    float judged = smoothstep(aVerdict.y, aVerdict.y + 0.35, uClock);
    float worsened = smoothstep(aVerdict.z, aVerdict.z + 0.35, uClock);
    vec3 vc = mix(verdictTone(aVerdict.w), verdictTone(aVerdict.x), worsened);
    float again = step(aVerdict.y + 0.01, aVerdict.z) * step(aVerdict.z, uClock);
    float ping = checking * exp(-max(0.0, uClock - aVerdict.y) * 3.5) + again * exp(-max(0.0, uClock - aVerdict.z) * 3.5);
    col = mix(col, vc, judged);
    s += ping * 3.2 + judged * 0.7;
    a = max(a, checking);
  }
}
`;

export const particleVertex = `
${placement}
${overlay}
attribute float size;
attribute float alpha;
attribute vec3 tint;
varying vec3 vTint;
varying float vAlpha;
varying float vFog;
void main() {
  if (hidden()) {
    gl_PointSize = 0.0;
    gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
    return;
  }
  vec3 col = tint;
  float a = alpha;
  float s = size;
  overlayHit(col, a, s);
  vTint = col;
  vAlpha = a;
  vec4 mv = modelViewMatrix * vec4(placed(), 1.0);
  float centre = -(modelViewMatrix * vec4(0.0, 0.0, 0.0, 1.0)).z;
  vFog = 1.0 - smoothstep(-0.7, 1.3, -mv.z - centre) * 0.62;
  gl_PointSize = clamp(s * uScale / -mv.z, 1.5, 72.0);
  gl_Position = projectionMatrix * mv;
}`;

export const particleFragment = `
uniform float uGlow;
varying vec3 vTint;
varying float vAlpha;
varying float vFog;
void main() {
  vec2 c = gl_PointCoord - 0.5;
  float d = length(c);
  if (d > 0.5) discard;
  float core = smoothstep(0.24, 0.05, d);
  float halo = exp(-d * d * 22.0) * uGlow;
  float membrane = smoothstep(0.36, 0.41, d) * smoothstep(0.48, 0.42, d) * 0.26;
  float a = clamp(core + halo + membrane, 0.0, 1.0) * vAlpha * vFog;
  gl_FragColor = vec4(vTint * (0.85 + core * 0.45), a);
}`;

export const pickVertex = `
${placement}
attribute float size;
attribute float alpha;
attribute float pickId;
varying float vId;
varying float vAlpha;
void main() {
  vId = pickId;
  vAlpha = max(alpha, aRole.z >= 0.0 || aVerdict.x > 0.5 ? 1.0 : 0.0);
  if (hidden()) {
    gl_PointSize = 0.0;
    gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
    return;
  }
  vec4 mv = modelViewMatrix * vec4(placed(), 1.0);
  gl_PointSize = max(clamp(size * uScale / -mv.z, 1.5, 72.0), 7.0);
  gl_Position = projectionMatrix * mv;
}`;

export const pickFragment = `
varying float vId;
varying float vAlpha;
void main() {
  if (vAlpha < 0.2 || length(gl_PointCoord - 0.5) > 0.5) discard;
  float id = vId + 1.0;
  gl_FragColor = vec4(mod(id, 256.0), mod(floor(id / 256.0), 256.0), floor(id / 65536.0), 255.0) / 255.0;
}`;

export const arcVertex = `
${placement}
${overlay}
attribute float aT;
uniform vec3 uInk;
varying vec3 vTint;
varying float vAlpha;
varying float vT;
varying float vSeed;
void main() {
  vSeed = aSeed;
  vec3 col = uInk;
  float a = 0.0;
  float s = 0.0;
  overlayHit(col, a, s);
  float d = aRole.x >= 0.0 ? stagger(uPhaseA.y, aRole.x) : 0.0;
  float k = aRole.y >= 0.0 ? stagger(uPhaseA.z, aRole.y) : 0.0;
  float reach = max(d, k);
  vec3 target = placed();
  vec3 mid = (uProbe + target) * 0.5;
  vec3 dir = target - uProbe;
  vec3 bend = normalize(cross(dir, vec3(0.0, 1.0, 0.0)) + vec3(0.0001)) * length(dir) * 0.22 * (aSeed - 0.5);
  float t = aT * reach;
  float u = 1.0 - t;
  vec3 p = u * u * uProbe + 2.0 * u * t * (mid + bend) + t * t * target;
  vTint = col;
  vAlpha = reach * (0.22 + 0.55 * (1.0 - aRole.z)) * (aRole.z >= 0.0 ? 1.0 - pulled() * 0.55 : 1.0) * (1.0 - uPhaseB.w);
  vT = aT;
  gl_Position = projectionMatrix * modelViewMatrix * vec4(p, 1.0);
}`;

export const arcFragment = `
uniform float uTime;
uniform float uMotion;
varying vec3 vTint;
varying float vAlpha;
varying float vT;
varying float vSeed;
void main() {
  float head = fract(uTime * 0.45 * uMotion + vSeed);
  float glow = exp(-pow((vT - head) * 7.0, 2.0)) * uMotion;
  float a = vAlpha * (0.35 + 0.65 * smoothstep(0.0, 0.35, vT) + glow * 1.4);
  gl_FragColor = vec4(vTint * (1.0 + glow), a);
}`;

const vec = ([r, g, b]: Rgb) => new THREE.Vector3(r, g, b);

export function vivid([r, g, b]: Rgb, gain: number): Rgb {
  const l = r * 0.3 + g * 0.45 + b * 0.25;
  const push = (c: number) => Math.min(1, Math.max(0, l + (c - l) * gain));
  return [push(r), push(g), push(b)];
}

export interface EngineUniforms {
  [name: string]: { value: unknown };
  uTime: { value: number };
  uClock: { value: number };
  uMotion: { value: number };
  uDensity: { value: number };
  uBreath: { value: number };
  uPhaseA: { value: THREE.Vector4 };
  uPhaseB: { value: THREE.Vector4 };
  uProbe: { value: THREE.Vector3 };
  uScale: { value: number };
  uIngest: { value: number };
  uRing: { value: THREE.Vector2 };
  uGlow: { value: number };
  uInk: { value: THREE.Vector3 };
  uDense: { value: THREE.Vector3 };
  uKeyword: { value: THREE.Vector3 };
  uFused: { value: THREE.Vector3 };
  uSupported: { value: THREE.Vector3 };
  uPartial: { value: THREE.Vector3 };
  uUnsupported: { value: THREE.Vector3 };
}

export function engineUniforms(palette: Palette): EngineUniforms {
  const verdictGain = palette.dark ? 3 : 1.4;
  return {
    uTime: { value: 0 },
    uClock: { value: 0 },
    uMotion: { value: 1 },
    uDensity: { value: 1 },
    uBreath: { value: 0.012 },
    uPhaseA: { value: new THREE.Vector4(0, 0, 0, 0) },
    uPhaseB: { value: new THREE.Vector4(0, 0, 0, 0) },
    uProbe: { value: new THREE.Vector3() },
    uScale: { value: 10 },
    uIngest: { value: 0 },
    uRing: { value: new THREE.Vector2(-1, 0) },
    uGlow: { value: palette.dark ? 0.6 : 0.16 },
    uInk: { value: palette.dark ? new THREE.Vector3(1, 1, 1) : new THREE.Vector3(0, 0, 0) },
    uDense: { value: vec(palette.dense) },
    uKeyword: { value: vec(palette.keyword) },
    uFused: { value: vec(palette.fused) },
    uSupported: { value: vec(vivid(palette.supported, verdictGain)) },
    uPartial: { value: vec(vivid(palette.partial, verdictGain)) },
    uUnsupported: { value: vec(vivid(palette.unsupported, verdictGain)) },
  };
}
