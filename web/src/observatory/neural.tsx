import { useFrame } from "@react-three/fiber";
import { useEffect, useMemo, useRef } from "react";
import * as THREE from "three";
import { bend, dendrite } from "./geometry";
import type { Link, Styling } from "./model";
import { prefersReducedMotion } from "./palette";

const SEGMENTS = 7;
const TRAIL = 5;
const SPEED = 0.16;

const sparkVertex = `
attribute float size;
attribute float alpha;
attribute vec3 tint;
uniform float uScale;
varying float vAlpha;
varying vec3 vTint;
void main() {
  vAlpha = alpha;
  vTint = tint;
  vec4 mv = modelViewMatrix * vec4(position, 1.0);
  gl_PointSize = clamp(size * uScale / -mv.z, 1.0, 48.0);
  gl_Position = projectionMatrix * mv;
}`;

const sparkFragment = `
varying float vAlpha;
varying vec3 vTint;
void main() {
  float d = length(gl_PointCoord - 0.5);
  if (d > 0.5) discard;
  float a = (smoothstep(0.5, 0.0, d) * 0.7 + smoothstep(0.18, 0.0, d)) * vAlpha;
  gl_FragColor = vec4(vTint, a);
}`;

function sparkGeometry(count: number) {
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(count * 3), 3));
  g.setAttribute("size", new THREE.BufferAttribute(new Float32Array(count), 1));
  g.setAttribute("alpha", new THREE.BufferAttribute(new Float32Array(count), 1));
  g.setAttribute("tint", new THREE.BufferAttribute(new Float32Array(count * 3), 3));
  g.boundingSphere = new THREE.Sphere(new THREE.Vector3(), 3);
  return g;
}

function Sparks({ geometry, dark, update }: { geometry: THREE.BufferGeometry; dark: boolean; update: (delta: number) => void }) {
  const material = useRef<THREE.ShaderMaterial>(null);
  const uniforms = useMemo(() => ({ uScale: { value: 10 } }), []);
  useFrame(({ size, gl }, delta) => {
    const m = material.current;
    if (m) m.uniforms.uScale!.value = size.height * gl.getPixelRatio() * 0.018;
    update(Math.min(delta, 0.05));
    for (const name of ["position", "size", "alpha", "tint"]) geometry.getAttribute(name).needsUpdate = true;
  });
  return (
    <points geometry={geometry} raycast={() => null} frustumCulled={false}>
      <shaderMaterial
        ref={material}
        vertexShader={sparkVertex}
        fragmentShader={sparkFragment}
        uniforms={uniforms}
        transparent
        depthWrite={false}
        blending={dark ? THREE.AdditiveBlending : THREE.NormalBlending}
      />
    </points>
  );
}

export function Dendrites({ positions, styling, pairs, dark }: { positions: Float32Array; styling: Styling; pairs: Uint32Array; dark: boolean }) {
  const geometry = useMemo(() => {
    const edges = pairs.length / 2;
    const pos = new Float32Array(edges * SEGMENTS * 6);
    const col = new Float32Array(edges * SEGMENTS * 6);
    const strength = dark ? 0.2 : 0.4;
    for (let e = 0; e < edges; e++) {
      const a = pairs[e * 2]!;
      const b = pairs[e * 2 + 1]!;
      const curve = bend(e);
      const w = Math.min(styling.alphas[a] ?? 0, styling.alphas[b] ?? 0) * strength;
      for (let s = 0; s < SEGMENTS; s++) {
        for (let end = 0; end < 2; end++) {
          const t = (s + end) / SEGMENTS;
          const v = (e * SEGMENTS + s) * 6 + end * 3;
          dendrite(positions, a, b, curve, t, pos, v);
          const taper = 0.18 + 0.82 * Math.abs(2 * t - 1) ** 2;
          for (let c = 0; c < 3; c++) col[v + c] = (styling.colors[a * 3 + c]! * (1 - t) + styling.colors[b * 3 + c]! * t) * w * taper;
        }
      }
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    g.setAttribute("color", new THREE.BufferAttribute(col, 3));
    return g;
  }, [pairs, positions, styling, dark]);
  useEffect(() => () => geometry.dispose(), [geometry]);
  return (
    <lineSegments geometry={geometry} raycast={() => null}>
      <lineBasicMaterial vertexColors transparent opacity={dark ? 1 : 0.45} blending={dark ? THREE.AdditiveBlending : THREE.NormalBlending} depthWrite={false} />
    </lineSegments>
  );
}

interface Pulse {
  edge: number;
  forward: boolean;
  t: number;
  flash: number;
  at: number;
}

export function Signals({ positions, pairs, edges, dark, count }: { positions: Float32Array; pairs: Uint32Array; edges: number[][]; dark: boolean; count: number }) {
  const total = pairs.length / 2;
  const n = total ? Math.min(count, Math.ceil(total / 6)) : 0;
  const geometry = useMemo(() => sparkGeometry(n * (TRAIL + 1)), [n]);
  useEffect(() => () => geometry.dispose(), [geometry]);
  const pulses = useRef<Pulse[]>([]);
  const ink = dark ? 1 : 0;

  const update = (delta: number) => {
    const list = pulses.current;
    if (list.length !== n) pulses.current = Array.from({ length: n }, () => spawn(Math.random()));
    const pos = geometry.getAttribute("position").array as Float32Array;
    const size = geometry.getAttribute("size").array as Float32Array;
    const alpha = geometry.getAttribute("alpha").array as Float32Array;
    const tint = geometry.getAttribute("tint").array as Float32Array;
    tint.fill(ink);
    pulses.current.forEach((p, i) => {
      const a = pairs[p.edge * 2]!;
      const b = pairs[p.edge * 2 + 1]!;
      const [from, to] = p.forward ? [a, b] : [b, a];
      const length = Math.hypot(positions[to * 3]! - positions[from * 3]!, positions[to * 3 + 1]! - positions[from * 3 + 1]!, positions[to * 3 + 2]! - positions[from * 3 + 2]!);
      p.t += (delta * SPEED) / Math.max(length, 0.02);
      p.flash = Math.max(0, p.flash - delta * 1.6);
      if (p.t >= 1) {
        p.flash = 1;
        p.at = to;
        const next = (edges[to] ?? []).filter((e) => e !== p.edge);
        if (next.length && Math.random() > 0.12) {
          p.edge = next[Math.floor(Math.random() * next.length)]!;
          p.forward = pairs[p.edge * 2] === to;
          p.t = 0;
        } else Object.assign(p, spawn(0), { flash: p.flash, at: p.at });
      }
      const base = i * (TRAIL + 1);
      for (let k = 0; k < TRAIL; k++) {
        const t = Math.max(0, p.t - k * 0.045);
        const curveT = p.forward ? t : 1 - t;
        dendrite(positions, a, b, bend(p.edge), curveT, pos, (base + k) * 3);
        size[base + k] = 0.55 * (1 - k / TRAIL);
        alpha[base + k] = p.t > 0 ? (1 - k / TRAIL) * 0.9 * Math.min(1, p.t * 6) : 0;
      }
      const burst = base + TRAIL;
      pos.set([positions[p.at * 3]!, positions[p.at * 3 + 1]!, positions[p.at * 3 + 2]!], burst * 3);
      size[burst] = 1.2 + (1 - p.flash) * 2.2;
      alpha[burst] = p.flash * p.flash * 0.8;
    });
  };

  function spawn(t: number): Pulse {
    const edge = Math.floor(Math.random() * total);
    return { edge, forward: Math.random() < 0.5, t: t * 0.8, flash: 0, at: pairs[edge * 2] ?? 0 };
  }

  if (!n || prefersReducedMotion()) return null;
  return <Sparks geometry={geometry} dark={dark} update={update} />;
}

export function LinkPulses({ links, anchor, positions, dark }: { links: Link[]; anchor: [number, number, number]; positions: Float32Array; dark: boolean }) {
  const geometry = useMemo(() => sparkGeometry(links.length * TRAIL), [links]);
  useEffect(() => () => geometry.dispose(), [geometry]);
  const clock = useRef(0);
  const update = (delta: number) => {
    clock.current += delta;
    const pos = geometry.getAttribute("position").array as Float32Array;
    const size = geometry.getAttribute("size").array as Float32Array;
    const alpha = geometry.getAttribute("alpha").array as Float32Array;
    const tint = geometry.getAttribute("tint").array as Float32Array;
    links.forEach((l, i) => {
      const phase = (clock.current * (0.35 + l.strength * 0.5) + i * 0.137) % 1;
      for (let k = 0; k < TRAIL; k++) {
        const t = Math.max(0, phase - k * 0.03);
        const v = (i * TRAIL + k) * 3;
        for (let c = 0; c < 3; c++) {
          pos[v + c] = anchor[c]! + (positions[l.to * 3 + c]! - anchor[c]!) * t;
          tint[v + c] = dark ? l.color[c]! : l.color[c]! * 0.6;
        }
        size[i * TRAIL + k] = 0.7 * (1 - k / TRAIL);
        alpha[i * TRAIL + k] = (1 - k / TRAIL) * l.strength * Math.sin(Math.PI * phase);
      }
    });
  };
  if (!links.length || prefersReducedMotion()) return null;
  return <Sparks geometry={geometry} dark={dark} update={update} />;
}
