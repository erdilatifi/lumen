import * as THREE from "three";
import { describe, expect, it } from "vitest";
import type { Palette } from "../model";
import { placeOnCpu, stagger } from "./place";
import { emptyLayer, orbitSlot } from "./roles";
import { engineUniforms, vivid } from "./shaders";

const palette: Palette = {
  dark: true,
  dense: [0, 1, 1],
  keyword: [1, 0.5, 0],
  fused: [1, 1, 1],
  supported: [0, 1, 0],
  partial: [1, 1, 0],
  unsupported: [1, 0, 0],
  faint: [0.4, 0.4, 0.4],
  clusters: [[0.5, 0.5, 0.5]],
};

function setup() {
  const positions = new Float32Array([0.5, 0.2, -0.1, -0.3, 0.4, 0.6]);
  const layer = emptyLayer(2);
  layer.role.set([0, -1, 0, 1], 4);
  orbitSlot([0, 0, 0], 0, 2, layer.orbitA, 3);
  orbitSlot([0, 0, 0], 1, 2, layer.orbitB, 3);
  const u = engineUniforms(palette);
  return { positions, layer, u, out: new THREE.Vector3() };
}

describe("stagger", () => {
  it("starts higher ranks later and finishes everyone by the end", () => {
    expect(stagger(0, 0)).toBe(0);
    expect(stagger(1, 0)).toBe(1);
    expect(stagger(1, 1)).toBe(1);
    expect(stagger(0.5, 1)).toBe(0);
    expect(stagger(0.3, 0)).toBeGreaterThan(stagger(0.3, 0.2));
  });
});

describe("place on cpu", () => {
  it("keeps chunks at home before fusion", () => {
    const { positions, layer, u, out } = setup();
    expect(placeOnCpu(u, layer, positions, 1, out).toArray()).toEqual(Array.from(positions.subarray(3, 6)));
  });

  it("pulls members onto the fused orbit and leaves others alone", () => {
    const { positions, layer, u, out } = setup();
    u.uPhaseA.value.w = 1;
    expect(placeOnCpu(u, layer, positions, 1, out).toArray().map((v) => +v.toFixed(5))).toEqual(Array.from(layer.orbitA.subarray(3, 6)).map((v) => +v.toFixed(5)));
    expect(placeOnCpu(u, layer, positions, 0, out).toArray()).toEqual(Array.from(positions.subarray(0, 3)));
  });

  it("moves to the reranked orbit and spins with time", () => {
    const { positions, layer, u, out } = setup();
    u.uPhaseA.value.w = 1;
    u.uPhaseB.value.x = 1;
    const target = new THREE.Vector3(...layer.orbitB.subarray(3, 6));
    expect(placeOnCpu(u, layer, positions, 1, out).distanceTo(target)).toBeLessThan(1e-6);
    u.uTime.value = 3;
    const spun = placeOnCpu(u, layer, positions, 1, out).clone();
    expect(spun.length()).toBeCloseTo(target.length(), 5);
    expect(spun.distanceTo(target)).toBeGreaterThan(0.01);
  });

  it("releases the orbit and shrinks the field on abstain", () => {
    const { positions, layer, u, out } = setup();
    u.uPhaseA.value.w = 1;
    u.uPhaseB.value.w = 1;
    expect(placeOnCpu(u, layer, positions, 1, out).toArray().map((v) => +v.toFixed(5))).toEqual(Array.from(positions.subarray(3, 6)).map((v) => +(v * 0.88).toFixed(5)));
  });
});

describe("verdict tint", () => {
  it("pushes pastel verdict tokens away from grey so bloom keeps their hue", () => {
    const pastel: [number, number, number] = [0.61, 0.85, 0.69];
    const [r, g, b] = vivid(pastel, 3);
    expect(g - r).toBeGreaterThan((pastel[1] - pastel[0]) * 2);
    expect(Math.max(r, g, b)).toBeLessThanOrEqual(1);
    expect(Math.min(r, g, b)).toBeGreaterThanOrEqual(0);
    expect(vivid(pastel, 1)).toEqual(pastel);
  });
});
