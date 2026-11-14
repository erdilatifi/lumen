import type * as THREE from "three";
import type { QueryLayer } from "./roles";
import { ORBIT_SPIN, type EngineUniforms } from "./shaders";

const smooth = (a: number, b: number, x: number) => {
  const t = Math.min(1, Math.max(0, (x - a) / (b - a)));
  return t * t * (3 - 2 * t);
};

export function stagger(p: number, r: number) {
  const from = Math.min(1, Math.max(0, r)) * 0.55;
  return smooth(from, from + 0.45, p);
}

export function placeOnCpu(u: EngineUniforms, layer: QueryLayer, positions: Float32Array, i: number, out: THREE.Vector3) {
  const ab = u.uPhaseB.value.w;
  const shrink = 1 - ab * 0.12;
  out.set(positions[i * 3]! * shrink, positions[i * 3 + 1]! * shrink, positions[i * 3 + 2]! * shrink);
  const rank = layer.role[i * 4 + 2] ?? -1;
  if (rank < 0) return out;
  const f = stagger(u.uPhaseA.value.w, rank) * (1 - ab);
  if (f <= 0) return out;
  const r = smooth(0, 1, u.uPhaseB.value.x);
  const p = u.uProbe.value;
  const ox = layer.orbitA[i * 3]! + (layer.orbitB[i * 3]! - layer.orbitA[i * 3]!) * r - p.x;
  const oy = layer.orbitA[i * 3 + 1]! + (layer.orbitB[i * 3 + 1]! - layer.orbitA[i * 3 + 1]!) * r - p.y;
  const oz = layer.orbitA[i * 3 + 2]! + (layer.orbitB[i * 3 + 2]! - layer.orbitA[i * 3 + 2]!) * r - p.z;
  const a = u.uTime.value * ORBIT_SPIN * u.uMotion.value;
  const c = Math.cos(a);
  const s = Math.sin(a);
  const tx = p.x + ox * c - oz * s;
  const ty = p.y + oy;
  const tz = p.z + ox * s + oz * c;
  return out.set(out.x + (tx - out.x) * f, out.y + (ty - out.y) * f, out.z + (tz - out.z) * f);
}
