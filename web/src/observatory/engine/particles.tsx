import { useFrame } from "@react-three/fiber";
import { useEffect, useMemo, useRef, type RefObject } from "react";
import * as THREE from "three";
import type { Styling } from "../model";
import { prefersReducedMotion } from "../palette";
import { usePointPicking } from "../picking";
import type { QueryLayer } from "./roles";
import { useShaderMaterial } from "./material";
import { seedOf } from "./seed";
import { arcFragment, arcVertex, particleFragment, particleVertex, pickFragment, pickVertex, type EngineUniforms } from "./shaders";

function attr(g: THREE.BufferGeometry, name: string, array: Float32Array, size: number) {
  g.setAttribute(name, new THREE.BufferAttribute(array, size));
}

function writeLayer(g: THREE.BufferGeometry, layer: QueryLayer) {
  for (const [name, array] of [
    ["aOrbitA", layer.orbitA],
    ["aOrbitB", layer.orbitB],
    ["aRole", layer.role],
    ["aVerdict", layer.verdict],
  ] as const) {
    const a = g.getAttribute(name) as THREE.BufferAttribute | undefined;
    if (a && a.array.length === array.length) {
      (a.array as Float32Array).set(array);
      a.needsUpdate = true;
    }
  }
}

export interface ParticlesProps {
  positions: Float32Array;
  morphTarget?: Float32Array | null;
  morph?: RefObject<number>;
  styling: Styling;
  layer: QueryLayer;
  fresh: Uint8Array | null;
  still: boolean;
  dark: boolean;
  uniforms: EngineUniforms;
  onHover: (index: number | null, x: number, y: number) => void;
  onSelect: (index: number | null) => void;
}

export function Particles({ positions, morphTarget, morph, styling, layer, fresh, still, dark, uniforms, onHover, onSelect }: ParticlesProps) {
  const geometry = useMemo(() => {
    const g = new THREE.BufferGeometry();
    const n = positions.length / 3;
    attr(g, "position", positions.slice(), 3);
    attr(g, "tint", new Float32Array(n * 3), 3);
    attr(g, "size", new Float32Array(n), 1);
    attr(g, "alpha", new Float32Array(n), 1);
    attr(g, "aOrbitA", new Float32Array(n * 3), 3);
    attr(g, "aOrbitB", new Float32Array(n * 3), 3);
    attr(g, "aRole", new Float32Array(n * 4).fill(-1), 4);
    attr(g, "aVerdict", new Float32Array(n * 4), 4);
    attr(g, "aSeed", Float32Array.from({ length: n }, (_, i) => seedOf(i)), 1);
    attr(g, "aBorn", new Float32Array(n), 1);
    g.boundingSphere = new THREE.Sphere(new THREE.Vector3(), 3);
    return g;
  }, [positions]);
  useEffect(() => () => geometry.dispose(), [geometry]);
  useEffect(() => writeLayer(geometry, layer), [geometry, layer]);

  useEffect(() => {
    const born = geometry.getAttribute("aBorn") as THREE.BufferAttribute;
    const out = born.array as Float32Array;
    out.fill(0);
    if (fresh && !still) {
      let k = 0;
      fresh.forEach((f, i) => {
        if (f && i < out.length) out[i] = uniforms.uTime.value + 0.001 + (k++ % 400) * 0.006;
      });
    }
    born.needsUpdate = true;
  }, [geometry, fresh, still, uniforms]);

  const settled = useRef(false);
  useEffect(() => {
    settled.current = false;
  }, [styling, geometry]);
  const lastMix = useRef(-1);

  useFrame((_, delta) => {
    if (morphTarget && morph && morph.current !== lastMix.current) {
      const t = morph.current;
      const e = t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2;
      const a = geometry.getAttribute("position") as THREE.BufferAttribute;
      const out = a.array as Float32Array;
      for (let i = 0; i < out.length; i++) out[i] = positions[i]! + (morphTarget[i]! - positions[i]!) * e;
      a.needsUpdate = true;
      lastMix.current = t;
    }
    if (settled.current) return;
    const k = prefersReducedMotion() ? 1 : Math.min(1, delta * 7);
    let moving = false;
    const ease = (name: string, target: Float32Array) => {
      const a = geometry.getAttribute(name) as THREE.BufferAttribute;
      const cur = a.array as Float32Array;
      for (let i = 0; i < cur.length; i++) {
        const d = target[i]! - cur[i]!;
        if (Math.abs(d) > 0.002) {
          cur[i] = cur[i]! + d * k;
          moving = true;
        } else cur[i] = target[i]!;
      }
      a.needsUpdate = true;
    };
    ease("tint", styling.colors);
    ease("size", styling.sizes);
    ease("alpha", styling.alphas);
    settled.current = !moving;
  });

  const pickMaterial = useMemo(() => new THREE.ShaderMaterial({ vertexShader: pickVertex, fragmentShader: pickFragment, uniforms }), [uniforms]);
  useEffect(() => () => pickMaterial.dispose(), [pickMaterial]);
  usePointPicking(geometry, pickMaterial, onHover, onSelect);
  const material = useShaderMaterial(uniforms, particleVertex, particleFragment, dark);

  return <points geometry={geometry} material={material} raycast={() => null} frustumCulled={false} />;
}

const ARC_STEPS = 18;

export function Arcs({ positions, layer, dark, uniforms }: { positions: Float32Array; layer: QueryLayer; dark: boolean; uniforms: EngineUniforms }) {
  const geometry = useMemo(() => {
    const members = layer.members;
    const verts = members.length * ARC_STEPS * 2;
    const g = new THREE.BufferGeometry();
    const pos = new Float32Array(verts * 3);
    const orbitA = new Float32Array(verts * 3);
    const orbitB = new Float32Array(verts * 3);
    const role = new Float32Array(verts * 4);
    const verdict = new Float32Array(verts * 4);
    const seed = new Float32Array(verts);
    const t = new Float32Array(verts);
    let v = 0;
    for (const i of members) {
      for (let s = 0; s < ARC_STEPS; s++) {
        for (const end of [0, 1]) {
          pos.set(positions.subarray(i * 3, i * 3 + 3), v * 3);
          orbitA.set(layer.orbitA.subarray(i * 3, i * 3 + 3), v * 3);
          orbitB.set(layer.orbitB.subarray(i * 3, i * 3 + 3), v * 3);
          role.set(layer.role.subarray(i * 4, i * 4 + 4), v * 4);
          verdict.set(layer.verdict.subarray(i * 4, i * 4 + 4), v * 4);
          seed[v] = seedOf(i);
          t[v] = (s + end) / ARC_STEPS;
          v++;
        }
      }
    }
    attr(g, "position", pos, 3);
    attr(g, "aOrbitA", orbitA, 3);
    attr(g, "aOrbitB", orbitB, 3);
    attr(g, "aRole", role, 4);
    attr(g, "aVerdict", verdict, 4);
    attr(g, "aSeed", seed, 1);
    attr(g, "aBorn", new Float32Array(verts), 1);
    attr(g, "aT", t, 1);
    return g;
  }, [positions, layer]);
  useEffect(() => () => geometry.dispose(), [geometry]);
  const material = useShaderMaterial(uniforms, arcVertex, arcFragment, dark);
  if (!layer.members.length) return null;
  return <lineSegments geometry={geometry} material={material} raycast={() => null} frustumCulled={false} />;
}
