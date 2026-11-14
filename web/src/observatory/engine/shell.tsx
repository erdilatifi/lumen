import { useFrame } from "@react-three/fiber";
import { useEffect, useMemo, useRef } from "react";
import * as THREE from "three";
import type { Palette } from "../model";
import { directionHistogram, paintRing, RING_RADIUS, RING_TICKS, SHELL_RADIUS, uniqueDirections } from "./instrument";
import { useShaderMaterial } from "./material";
import { seedOf } from "./seed";
import { orbitRadius, U, V, type QueryLayer } from "./roles";
import { ORBIT_SPIN, type EngineUniforms } from "./shaders";
import type { Timeline } from "./timeline";

const blendFor = (dark: boolean) => (dark ? THREE.AdditiveBlending : THREE.NormalBlending);

function busy(u: EngineUniforms) {
  const a = u.uPhaseA.value;
  const b = u.uPhaseB.value;
  const live = [a.x, a.y, a.z, a.w, b.x, b.y, b.z].some((p) => p > 0 && p < 1);
  return live ? 1 : 0;
}

const spikeVertex = `
attribute float aLen;
attribute float aHit;
attribute float aOuter;
uniform float uTime;
uniform float uMotion;
uniform vec4 uPhaseA;
uniform vec4 uPhaseB;
uniform vec3 uInk;
uniform vec3 uFused;
varying vec3 vTint;
varying float vAlpha;
void main() {
  vec3 dir = normalize(position);
  float shimmer = 0.85 + 0.15 * sin(uTime * 1.3 + dot(dir, vec3(7.1, 3.3, 5.7))) * uMotion;
  float hit = aHit * uPhaseA.w * (1.0 - uPhaseB.w);
  float len = (aLen * shimmer + hit * 0.16) * (1.0 - uPhaseB.w * 0.6);
  vec3 p = dir * (${SHELL_RADIUS.toFixed(3)} + 0.02 + aOuter * len);
  vTint = mix(uInk, uFused, hit);
  vAlpha = (0.16 + aLen * 1.4 + hit * 0.7) * (1.0 - aOuter * 0.7) * (1.0 - uPhaseB.w * 0.6);
  gl_Position = projectionMatrix * modelViewMatrix * vec4(p * (1.0 - uPhaseB.w * 0.08), 1.0);
}`;

const plainFragment = `
varying vec3 vTint;
varying float vAlpha;
void main() { gl_FragColor = vec4(vTint, vAlpha); }`;

const nodeVertex = `
uniform float uScale;
void main() {
  vec4 mv = modelViewMatrix * vec4(position, 1.0);
  gl_PointSize = clamp(0.32 * uScale / -mv.z, 1.0, 6.0);
  gl_Position = projectionMatrix * mv;
}`;

const nodeFragment = `
uniform vec3 uInk;
uniform float uOpacity;
void main() {
  float d = length(gl_PointCoord - 0.5);
  if (d > 0.5) discard;
  gl_FragColor = vec4(uInk, smoothstep(0.5, 0.1, d) * uOpacity);
}`;

function setOpacity(m: THREE.ShaderMaterial, value: number) {
  m.uniforms.uOpacity!.value = value;
}

export function GeodesicShell({ positions, layer, detail, dark, uniforms }: { positions: Float32Array; layer: QueryLayer; detail: number; dark: boolean; uniforms: EngineUniforms }) {
  const group = useRef<THREE.Group>(null);
  const wire = useRef<THREE.LineBasicMaterial>(null);
  const nodeUniforms = useMemo(() => ({ uInk: uniforms.uInk, uScale: uniforms.uScale, uOpacity: { value: 0.25 } }), [uniforms]);
  const nodes = useShaderMaterial(nodeUniforms, nodeVertex, nodeFragment, dark);
  const spikeMaterial = useShaderMaterial(uniforms, spikeVertex, plainFragment, dark);
  const { lines, points, directions } = useMemo(() => {
    const ico = new THREE.IcosahedronGeometry(SHELL_RADIUS, detail);
    const lines = new THREE.WireframeGeometry(ico);
    const directions = uniqueDirections(ico.getAttribute("position").array);
    const points = new THREE.BufferGeometry();
    const scaled = directions.map((c) => c * SHELL_RADIUS);
    points.setAttribute("position", new THREE.BufferAttribute(scaled, 3));
    ico.dispose();
    return { lines, points, directions };
  }, [detail]);
  useEffect(() => () => (lines.dispose(), points.dispose()), [lines, points]);

  const mass = useMemo(() => directionHistogram(positions, directions), [positions, directions]);
  const spikes = useMemo(() => {
    const hits = directionHistogram(positions, directions, layer.members);
    const n = directions.length / 3;
    const maxMass = Math.max(1, ...mass);
    const maxHits = Math.max(1, ...hits);
    const g = new THREE.BufferGeometry();
    const pos = new Float32Array(n * 6);
    const len = new Float32Array(n * 2);
    const hit = new Float32Array(n * 2);
    const outer = new Float32Array(n * 2);
    for (let d = 0; d < n; d++) {
      for (const end of [0, 1]) {
        pos.set(directions.subarray(d * 3, d * 3 + 3), (d * 2 + end) * 3);
        len[d * 2 + end] = 0.015 + 0.2 * Math.sqrt(mass[d]! / maxMass);
        hit[d * 2 + end] = hits[d]! / maxHits;
        outer[d * 2 + end] = end;
      }
    }
    g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    g.setAttribute("aLen", new THREE.BufferAttribute(len, 1));
    g.setAttribute("aHit", new THREE.BufferAttribute(hit, 1));
    g.setAttribute("aOuter", new THREE.BufferAttribute(outer, 1));
    return g;
  }, [positions, directions, mass, layer.members]);
  useEffect(() => () => spikes.dispose(), [spikes]);

  useFrame(() => {
    const g = group.current;
    if (!g) return;
    const u = uniforms;
    const ab = u.uPhaseB.value.w;
    g.rotation.y = u.uTime.value * 0.025;
    g.scale.setScalar(1 - ab * 0.08);
    const query = u.uRing.value.y;
    const glow = (dark ? 0.06 : 0.09) * (1 - query * 0.45) + busy(u) * 0.025 + u.uIngest.value * 0.06;
    if (wire.current) wire.current.opacity = glow * (1 - ab * 0.6);
    setOpacity(nodes, glow * 3.5 * (1 - ab * 0.6));
  });

  const ink = dark ? "#ffffff" : "#000000";
  return (
    <group ref={group}>
      <lineSegments geometry={lines} raycast={() => null}>
        <lineBasicMaterial ref={wire} color={ink} transparent opacity={0.07} depthWrite={false} blending={blendFor(dark)} />
      </lineSegments>
      <points geometry={points} material={nodes} raycast={() => null} />
      <lineSegments geometry={spikes} material={spikeMaterial} raycast={() => null} frustumCulled={false} />
    </group>
  );
}

const ringVertex = `
attribute float aFrac;
attribute float aOuter;
attribute float aRow;
attribute vec3 aColor;
attribute float aLit;
attribute float aOn;
uniform float uTime;
uniform float uClock;
uniform float uMotion;
uniform vec3 uInk;
uniform vec3 uDense;
uniform vec2 uRing;
varying vec3 vTint;
varying float vAlpha;
void main() {
  float a = ${Math.PI.toFixed(6)} - aFrac * ${(Math.PI * 2).toFixed(6)};
  float lit = aOn * step(aLit, uClock);
  float fresh = lit * exp(-max(0.0, uClock - aLit) * 3.0);
  float sweep = pow(max(0.0, cos(a + uTime * 0.6)), 24.0) * uMotion * (1.0 - uRing.y);
  float ingest = uRing.x >= 0.0 ? step(aFrac, uRing.x) * (1.0 - aRow) : 0.0;
  float major = step(0.92, fract(aFrac * 12.0 + 0.04));
  float len = 0.018 + major * 0.03 + aOn * 0.03 + lit * 0.06 + fresh * 0.08 + sweep * 0.05 + ingest * 0.07;
  float r = ${RING_RADIUS.toFixed(3)} - aRow * 0.075;
  vec3 dir = vec3(cos(a), 0.0, sin(a));
  vec3 p = dir * (r + aOuter * len * (aRow > 0.5 ? -1.0 : 1.0));
  vTint = mix(mix(uInk, uDense, ingest), aColor, lit);
  vAlpha = 0.1 + major * 0.12 + aOn * 0.12 + lit * 0.7 + sweep * 0.35 + ingest * 0.6;
  gl_Position = projectionMatrix * modelViewMatrix * vec4(p, 1.0);
}`;

export function StageRing({ timeline, palette, uniforms, dark }: { timeline: Timeline | null; palette: Palette; uniforms: EngineUniforms; dark: boolean }) {
  const geometry = useMemo(() => {
    const g = new THREE.BufferGeometry();
    const n = RING_TICKS * 2;
    const frac = new Float32Array(n * 2);
    const outer = new Float32Array(n * 2);
    const row = new Float32Array(n * 2);
    for (let i = 0; i < n; i++) {
      for (const end of [0, 1]) {
        frac[i * 2 + end] = ((i % RING_TICKS) + 0.5) / RING_TICKS;
        outer[i * 2 + end] = end;
        row[i * 2 + end] = i >= RING_TICKS ? 1 : 0;
      }
    }
    g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(n * 6), 3));
    g.setAttribute("aFrac", new THREE.BufferAttribute(frac, 1));
    g.setAttribute("aOuter", new THREE.BufferAttribute(outer, 1));
    g.setAttribute("aRow", new THREE.BufferAttribute(row, 1));
    g.setAttribute("aColor", new THREE.BufferAttribute(new Float32Array(n * 6), 3));
    g.setAttribute("aLit", new THREE.BufferAttribute(new Float32Array(n * 2), 1));
    g.setAttribute("aOn", new THREE.BufferAttribute(new Float32Array(n * 2), 1));
    return g;
  }, []);
  useEffect(() => () => geometry.dispose(), [geometry]);
  useEffect(() => {
    const paint = paintRing(timeline, palette);
    const color = geometry.getAttribute("aColor") as THREE.BufferAttribute;
    const lit = geometry.getAttribute("aLit") as THREE.BufferAttribute;
    const on = geometry.getAttribute("aOn") as THREE.BufferAttribute;
    for (let i = 0; i < RING_TICKS * 2; i++) {
      for (const end of [0, 1]) {
        (color.array as Float32Array).set(paint.color.subarray(i * 3, i * 3 + 3), (i * 2 + end) * 3);
        (lit.array as Float32Array)[i * 2 + end] = paint.lit[i]!;
        (on.array as Float32Array)[i * 2 + end] = paint.on[i]!;
      }
    }
    color.needsUpdate = lit.needsUpdate = on.needsUpdate = true;
  }, [geometry, timeline, palette]);
  const material = useShaderMaterial(uniforms, ringVertex, plainFragment, dark);
  return <lineSegments geometry={geometry} material={material} raycast={() => null} frustumCulled={false} />;
}

const coreVertex = `
uniform vec4 uPhaseA;
uniform vec4 uPhaseB;
uniform float uTime;
uniform float uMotion;
uniform float uScale;
varying float vAlpha;
void main() {
  float on = uPhaseA.x * (1.0 - uPhaseB.w * 0.7);
  float beat = 1.0 + 0.2 * sin(uTime * 4.0) * uMotion;
  vAlpha = on;
  vec4 mv = modelViewMatrix * vec4(position, 1.0);
  gl_PointSize = on * beat * 5.5 * uScale / -mv.z;
  gl_Position = projectionMatrix * mv;
}`;

const coreFragment = `
uniform vec3 uInk;
varying float vAlpha;
void main() {
  float d = length(gl_PointCoord - 0.5);
  if (d > 0.5) discard;
  float a = (smoothstep(0.5, 0.0, d) * 0.6 + smoothstep(0.12, 0.0, d)) * vAlpha;
  gl_FragColor = vec4(uInk, a);
}`;

function dashedCircle(radius: number, dashes: number, segments = 6) {
  const pts: number[] = [];
  for (let d = 0; d < dashes; d++) {
    const a0 = (d / dashes) * Math.PI * 2;
    const a1 = a0 + (Math.PI * 2 * 0.55) / dashes;
    for (let s = 0; s < segments; s++) {
      for (const t of [s / segments, (s + 1) / segments]) {
        const a = a0 + (a1 - a0) * t;
        for (let k = 0; k < 3; k++) pts.push((U[k]! * Math.cos(a) + V[k]! * Math.sin(a)) * radius);
      }
    }
  }
  return pts;
}

export function Probe({ layer, dark, uniforms }: { layer: QueryLayer; dark: boolean; uniforms: EngineUniforms }) {
  const group = useRef<THREE.Group>(null);
  const spin = useRef<THREE.Group>(null);
  const dense = useRef<THREE.Mesh>(null);
  const keyword = useRef<THREE.Mesh>(null);
  const orbit = useRef<THREE.LineBasicMaterial>(null);
  const n = layer.members.length;
  const packed = useMemo(() => layer.members.filter((i) => (layer.role[i * 4 + 3] ?? 0) > 0.5).length, [layer]);
  const core = useMemo(() => {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(3), 3));
    return g;
  }, []);
  const guides = useMemo(() => {
    const radii = [orbitRadius(0, n), ...(packed > 0 && packed < n ? [(orbitRadius(packed - 1, n) + orbitRadius(packed, n)) / 2] : []), orbitRadius(n - 1, n)];
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(radii.flatMap((r, i) => dashedCircle(r, 24 + i * 24))), 3));
    return g;
  }, [n, packed]);
  useEffect(() => () => (core.dispose(), guides.dispose()), [core, guides]);
  const coreMaterial = useShaderMaterial(uniforms, coreVertex, coreFragment, dark);

  useFrame(({ camera }) => {
    const u = uniforms;
    const a = u.uPhaseA.value;
    const ab = u.uPhaseB.value.w;
    group.current?.position.copy(u.uProbe.value);
    if (spin.current) spin.current.rotation.y = -u.uTime.value * ORBIT_SPIN * u.uMotion.value;
    const ring = (mesh: THREE.Mesh | null, p: number, base: number) => {
      if (!mesh) return;
      mesh.quaternion.copy(camera.quaternion);
      mesh.scale.setScalar(base + p * 0.5);
      (mesh.material as THREE.MeshBasicMaterial).opacity = p > 0 ? (1 - p) * 0.8 + 0.12 * (1 - ab) : 0;
    };
    ring(dense.current, a.y, 0.4);
    ring(keyword.current, a.z, 0.55);
    if (orbit.current) orbit.current.opacity = a.w * (1 - ab) * (dark ? 0.35 : 0.5);
  });

  if (!n) return null;
  return (
    <group ref={group}>
      <points geometry={core} material={coreMaterial} raycast={() => null} frustumCulled={false} />
      <mesh ref={dense} raycast={() => null}>
        <ringGeometry args={[0.19, 0.2, 96]} />
        <meshBasicMaterial color={`rgb(${uniforms.uDense.value.toArray().map((c) => Math.round(c * 255)).join(",")})`} transparent opacity={0} depthWrite={false} side={THREE.DoubleSide} blending={blendFor(dark)} />
      </mesh>
      <mesh ref={keyword} raycast={() => null}>
        <ringGeometry args={[0.19, 0.2, 96]} />
        <meshBasicMaterial color={`rgb(${uniforms.uKeyword.value.toArray().map((c) => Math.round(c * 255)).join(",")})`} transparent opacity={0} depthWrite={false} side={THREE.DoubleSide} blending={blendFor(dark)} />
      </mesh>
      <group ref={spin}>
        <lineSegments geometry={guides} raycast={() => null} frustumCulled={false}>
          <lineBasicMaterial ref={orbit} color={dark ? "#ffffff" : "#000000"} transparent opacity={0} depthWrite={false} blending={blendFor(dark)} />
        </lineSegments>
      </group>
    </group>
  );
}

const streamVertex = `
attribute float aSeed;
attribute vec3 aDir;
attribute vec3 aGoal;
uniform float uTime;
uniform float uIngest;
uniform float uScale;
uniform vec3 uDense;
varying float vAlpha;
varying vec3 vTint;
void main() {
  float phase = fract(uTime * 0.32 + aSeed);
  float e = 1.0 - pow(1.0 - phase, 3.0);
  float swirl = (1.0 - e) * 2.6;
  vec3 from = aDir * 2.1;
  from = vec3(from.x * cos(swirl) - from.z * sin(swirl), from.y, from.x * sin(swirl) + from.z * cos(swirl));
  vec3 p = mix(from, aGoal, e);
  vAlpha = uIngest * sin(3.14159 * phase);
  vTint = uDense;
  vec4 mv = modelViewMatrix * vec4(p, 1.0);
  gl_PointSize = uIngest * (1.0 + (1.0 - phase) * 1.6) * uScale / -mv.z;
  gl_Position = projectionMatrix * mv;
}`;

const streamFragment = `
varying float vAlpha;
varying vec3 vTint;
void main() {
  float d = length(gl_PointCoord - 0.5);
  if (d > 0.5) discard;
  gl_FragColor = vec4(vTint, smoothstep(0.5, 0.0, d) * vAlpha);
}`;

function sphere(u: number, v: number): [number, number, number] {
  const z = u * 2 - 1;
  const a = v * Math.PI * 2;
  const r = Math.sqrt(1 - z * z);
  return [r * Math.cos(a), r * Math.sin(a), z];
}

export function IngestStream({ count, dark, uniforms }: { count: number; dark: boolean; uniforms: EngineUniforms }) {
  const geometry = useMemo(() => {
    const g = new THREE.BufferGeometry();
    const seed = new Float32Array(count);
    const dir = new Float32Array(count * 3);
    const goal = new Float32Array(count * 3);
    for (let i = 0; i < count; i++) {
      seed[i] = seedOf(i);
      dir.set(sphere(seedOf(i + 7919), seedOf(i + 104729)), i * 3);
      const r = Math.cbrt(seedOf(i + 31337)) * 0.9;
      goal.set(sphere(seedOf(i + 50021), seedOf(i + 70001)).map((c) => c * r), i * 3);
    }
    g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(count * 3), 3));
    g.setAttribute("aSeed", new THREE.BufferAttribute(seed, 1));
    g.setAttribute("aDir", new THREE.BufferAttribute(dir, 3));
    g.setAttribute("aGoal", new THREE.BufferAttribute(goal, 3));
    return g;
  }, [count]);
  useEffect(() => () => geometry.dispose(), [geometry]);
  const material = useShaderMaterial(uniforms, streamVertex, streamFragment, dark);
  return <points geometry={geometry} material={material} raycast={() => null} frustumCulled={false} />;
}
