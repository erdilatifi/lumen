import { useFrame } from "@react-three/fiber";
import { useEffect, useMemo, useRef } from "react";
import * as THREE from "three";
import { LineMaterial } from "three/examples/jsm/lines/LineMaterial.js";
import { LineSegments2 } from "three/examples/jsm/lines/LineSegments2.js";
import { LineSegmentsGeometry } from "three/examples/jsm/lines/LineSegmentsGeometry.js";
import { inkBlend, inkFragment, shade } from "./ink";
import type { Link, Styling } from "./model";
import { prefersReducedMotion } from "./palette";

export type Flow = "in" | "out" | "none";

const TRAIL = 5;
const INK_BUDGET = 300;
const PULSE_ATTRIBUTES = ["position", "size", "alpha", "tint"] as const;

export function FatLines({ points, colors, width, dark }: { points: Float32Array; colors: Float32Array; width: number; dark: boolean }) {
  const line = useMemo(() => {
    const geometry = new LineSegmentsGeometry();
    geometry.setPositions(points);
    geometry.setColors(colors);
    const material = new LineMaterial({ linewidth: width, vertexColors: true, transparent: true, depthWrite: false, depthTest: false, ...inkBlend(dark) });
    const segments = new LineSegments2(geometry, material);
    segments.raycast = () => undefined;
    return segments;
  }, [points, colors, width, dark]);
  useEffect(
    () => () => {
      line.geometry.dispose();
      line.material.dispose();
    },
    [line],
  );
  return <primitive object={line} />;
}

export function Threads({
  positions,
  styling,
  pairs,
  documents,
  focus,
  regions,
  region,
  ink,
  dark,
}: {
  positions: Float32Array;
  styling: Styling;
  pairs: Uint32Array;
  documents: Uint16Array;
  focus: number | null;
  regions?: Uint16Array;
  region: number | null;
  ink: THREE.Color;
  dark: boolean;
}) {
  const geometry = useMemo(() => {
    const strands = pairs.length / 2;
    const pos = new Float32Array(strands * 6);
    const col = new Float32Array(strands * 6);
    let length = 0;
    for (let e = 0; e < strands; e++) length += Math.hypot(...[0, 1, 2].map((c) => positions[pairs[e * 2]! * 3 + c]! - positions[pairs[e * 2 + 1]! * 3 + c]!));
    const strength = (dark ? 0.07 : 0.085) * Math.min(1, INK_BUDGET / Math.max(length, 1e-6));
    for (let e = 0; e < strands; e++) {
      const a = pairs[e * 2]!;
      const b = pairs[e * 2 + 1]!;
      const outside = region !== null && regions !== undefined && (regions[a] !== region || regions[b] !== region);
      const weight = Math.min(styling.alphas[a] ?? 0, styling.alphas[b] ?? 0) * strength * (outside ? 0.2 : 1);
      for (let c = 0; c < 3; c++) {
        pos[e * 6 + c] = positions[a * 3 + c]!;
        pos[e * 6 + 3 + c] = positions[b * 3 + c]!;
        col[e * 6 + c] = shade(styling.colors[a * 3 + c]!, weight, dark);
        col[e * 6 + 3 + c] = shade(styling.colors[b * 3 + c]!, weight, dark);
      }
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    g.setAttribute("color", new THREE.BufferAttribute(col, 3));
    return g;
  }, [pairs, positions, styling, regions, region, dark]);
  useEffect(() => () => geometry.dispose(), [geometry]);

  const highlighted = useMemo(() => {
    if (focus === null) return null;
    const points: number[] = [];
    const colors: number[] = [];
    const own: number[] = [];
    for (let e = 0; e < pairs.length / 2; e++) if (documents[pairs[e * 2]!] === focus) own.push(e);
    own.forEach((e, k) => {
      for (let end = 0; end < 2; end++) {
        const i = pairs[e * 2 + end]!;
        const weight = 1 - 0.75 * ((k + end) / own.length);
        points.push(positions[i * 3]!, positions[i * 3 + 1]!, positions[i * 3 + 2]!);
        colors.push(shade(ink.r, weight, dark), shade(ink.g, weight, dark), shade(ink.b, weight, dark));
      }
    });
    return points.length ? { points: Float32Array.from(points), colors: Float32Array.from(colors) } : null;
  }, [focus, pairs, documents, positions, ink, dark]);

  return (
    <>
      <lineSegments geometry={geometry} raycast={() => null}>
        <lineBasicMaterial vertexColors transparent depthWrite={false} {...inkBlend(dark)} />
      </lineSegments>
      {highlighted && <FatLines points={highlighted.points} colors={highlighted.colors} width={1.6} dark={dark} />}
    </>
  );
}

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
  gl_PointSize = clamp(size * uScale / -mv.z, 1.5, 48.0);
  gl_Position = projectionMatrix * mv;
}`;

const sparkFragment = `
uniform float uPaper;
varying float vAlpha;
varying vec3 vTint;
${inkFragment}
void main() {
  float d = length(gl_PointCoord - 0.5);
  float a = (1.0 - smoothstep(0.3, 0.5, d)) * vAlpha;
  if (a < 0.004) discard;
  gl_FragColor = ink(vTint, a, uPaper);
}`;

export function LinkPulses({ links, anchor, positions, dark, flow }: { links: Link[]; anchor: [number, number, number]; positions: Float32Array; dark: boolean; flow: Flow }) {
  const material = useRef<THREE.ShaderMaterial>(null);
  const clock = useRef(0);
  const geometry = useMemo(() => {
    const count = links.length * TRAIL;
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(count * 3), 3));
    g.setAttribute("size", new THREE.BufferAttribute(new Float32Array(count), 1));
    g.setAttribute("alpha", new THREE.BufferAttribute(new Float32Array(count), 1));
    g.setAttribute("tint", new THREE.BufferAttribute(new Float32Array(count * 3), 3));
    g.boundingSphere = new THREE.Sphere(new THREE.Vector3(), 3);
    return g;
  }, [links]);
  useEffect(() => () => geometry.dispose(), [geometry]);
  const uniforms = useMemo(() => ({ uScale: { value: 10 }, uPaper: { value: dark ? 0 : 1 } }), [dark]);
  const still = !links.length || flow === "none" || prefersReducedMotion();

  useFrame(({ size, gl }, delta) => {
    const m = material.current;
    if (!m || still) return;
    m.uniforms.uScale!.value = size.height * gl.getPixelRatio() * 0.02;
    clock.current += Math.min(delta, 0.05);
    const pos = geometry.getAttribute("position").array as Float32Array;
    const sizes = geometry.getAttribute("size").array as Float32Array;
    const alpha = geometry.getAttribute("alpha").array as Float32Array;
    const tint = geometry.getAttribute("tint").array as Float32Array;
    for (let i = 0; i < links.length; i++) {
      const l = links[i]!;
      const phase = (clock.current * (0.4 + l.strength * 0.5) + i * 0.137) % 1;
      for (let k = 0; k < TRAIL; k++) {
        const along = Math.max(0, phase - k * 0.03);
        const t = flow === "in" ? 1 - along : along;
        const v = (i * TRAIL + k) * 3;
        for (let c = 0; c < 3; c++) {
          pos[v + c] = anchor[c]! + (positions[l.to * 3 + c]! - anchor[c]!) * t;
          tint[v + c] = l.color[c]!;
        }
        sizes[i * TRAIL + k] = 1.1 * (1 - k / TRAIL);
        alpha[i * TRAIL + k] = (1 - k / TRAIL) * Math.max(l.strength, 0.4) * Math.sin(Math.PI * phase);
      }
    }
    for (const name of PULSE_ATTRIBUTES) geometry.getAttribute(name).needsUpdate = true;
  });

  if (still) return null;
  return (
    <points geometry={geometry} raycast={() => null} frustumCulled={false}>
      <shaderMaterial ref={material} vertexShader={sparkVertex} fragmentShader={sparkFragment} uniforms={uniforms} transparent depthWrite={false} depthTest={false} {...inkBlend(dark)} />
    </points>
  );
}
