import { Canvas, useFrame, useThree, type Dpr, type ThreeEvent } from "@react-three/fiber";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { AdaptiveQuality, Bloom } from "./effects";
import { cloudEnvelope, documentThreads, fibonacciSphere, type Pillar, type Vec3 } from "./geometry";
import { inkBlend, shade } from "./ink";
import { NO_FOCUS, type Focus } from "./focus";
import { QUALITY_LABEL, type Link, type Quality, type Rgb, type Styling } from "./model";
import { prefersReducedMotion } from "./palette";
import { usePointPicking } from "./picking";
import { Rings, Settled, TagLayer, TagProjector, type Tag } from "./labels";
import type { Ring } from "./layouts";
import { FatLines, LinkPulses, Threads, type Flow } from "./threads";

const HOME: Vec3 = [0, 0.35, 2.7];
const EDGE = 1.2;
const ORIGIN: Vec3 = [0, 0, 0];
const POINT_SCALE = 0.02;
const SHIFT_SECONDS = 0.9;
const DPR_RANGE: Record<Quality, Dpr> = { 2: [1, 2], 1: [1, 1.5], 0: 1 };

const vertexShader = `
attribute float size;
attribute float alpha;
attribute float shape;
attribute vec3 tint;
attribute float region;
uniform float uScale;
uniform float uRegion;
uniform float uPoint;
uniform float uDim;
uniform float uScan;
uniform vec3 uScanOrigin;
uniform vec3 uInk;
varying vec3 vTint;
varying float vAlpha;
varying float vShape;
void main() {
  vec4 mv = modelViewMatrix * vec4(position, 1.0);
  float centre = -(modelViewMatrix * vec4(0.0, 0.0, 0.0, 1.0)).z;
  float fog = 1.0 - smoothstep(-0.7, 1.3, -mv.z - centre) * 0.55;
  float swept = uScan < 0.0 ? 0.0 : exp(-pow((distance(position, uScanOrigin) - uScan) * 9.0, 2.0));
  vTint = mix(tint, uInk, swept * 0.8);
  float point = abs(float(gl_VertexID) - uPoint) < 0.5 ? 1.0 : 0.0;
  if (alpha < 0.001 && point < 0.5) {
    gl_PointSize = 0.0;
    gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
    return;
  }
  float inRegion = uRegion >= 0.0 && abs(region - uRegion) < 0.5 ? 1.0 : 0.0;
  float fade = uDim * (1.0 - max(point, inRegion));
  vAlpha = clamp(alpha * fog * (1.0 - 0.86 * fade) + swept * 0.9 + point * uDim * 0.4, 0.0, 1.0);
  vShape = shape;
  gl_PointSize = clamp(size * uScale / -mv.z * (1.0 - 0.3 * fade + 0.3 * inRegion * uDim + 0.6 * point * uDim), 2.0, 64.0);
  gl_Position = projectionMatrix * mv;
}`;

const fragmentShader = `
uniform float uGlow;
varying vec3 vTint;
varying float vAlpha;
varying float vShape;
void main() {
  vec2 c = gl_PointCoord - 0.5;
  float round = length(c);
  float d = vShape < 0.5 ? round : vShape < 1.5 ? max(abs(c.x), abs(c.y)) * 1.2 : (abs(c.x) + abs(c.y)) * 0.95;
  float edge = fwidth(d);
  float body = 1.0 - smoothstep(0.3 - edge, 0.3 + edge, d);
  float halo = exp(-round * round * 26.0) * uGlow * (1.0 - body);
  float a = clamp(body + halo, 0.0, 1.0) * vAlpha;
  if (a < 0.004) discard;
  gl_FragColor = vec4(vTint, a);
}`;

export interface Scan {
  origin: Vec3;
  radius: number;
  key: string;
}

export interface Core {
  arcs: number[];
  busy: boolean;
  open: boolean;
}

export interface CellShell {
  centre: Vec3;
  radius: number;
  color: Rgb;
  weight: number;
}

interface ThreadSource {
  documents: Uint16Array;
  starts: Uint32Array;
}

interface Optics {
  scan: number;
  scanOrigin: Vec3;
}

interface SceneProps {
  positions: Float32Array;
  morphTarget?: Float32Array | null;
  morph?: RefObject<number>;
  styling: Styling;
  links: Link[];
  anchor: Vec3 | null;
  selected: number | null;
  hovered?: number | null;
  dark: boolean;
  focus?: Focus;
  regions?: Uint16Array;
  autoRotate: boolean;
  awake?: boolean;
  envelope?: boolean;
  cells?: CellShell[];
  threads?: ThreadSource | null;
  home?: Vec3;
  resetKey?: number;
  reticle?: boolean;
  scan?: Scan | null;
  flow?: Flow;
  core?: Core | null;
  pillars?: Pillar[];
  tags?: Tag[];
  rings?: Ring[];
  focusPillar?: number | null;
  onPillarHover?: (pillar: Pillar | null, x: number, y: number) => void;
  onPillarPick?: (pillar: Pillar) => void;
  onQuality?: (label: string) => void;
  onHover: (index: number | null, x: number, y: number) => void;
  onSelect: (index: number | null) => void;
}

function easeAttribute(geometry: THREE.BufferGeometry, name: string, target: Float32Array, k: number): boolean {
  const attr = geometry.getAttribute(name) as THREE.BufferAttribute;
  const cur = attr.array as Float32Array;
  let moving = false;
  for (let i = 0; i < cur.length; i++) {
    const d = target[i]! - cur[i]!;
    if (Math.abs(d) > 0.002) {
      cur[i] = cur[i]! + d * k;
      moving = true;
    } else cur[i] = target[i]!;
  }
  attr.needsUpdate = true;
  return moving;
}

const easeInOut = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2);

function Cloud({ positions, morphTarget, morph, styling, dark, focus = NO_FOCUS, regions, onHover, onSelect, opticsRef, liveRef }: SceneProps & { opticsRef: RefObject<Optics>; liveRef: RefObject<number> }) {
  const material = useRef<THREE.ShaderMaterial>(null);
  const count = positions.length / 3;
  const { geometry, from } = useMemo(() => {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(count * 3), 3));
    g.setAttribute("tint", new THREE.BufferAttribute(new Float32Array(count * 3), 3));
    g.setAttribute("size", new THREE.BufferAttribute(new Float32Array(count), 1));
    g.setAttribute("alpha", new THREE.BufferAttribute(new Float32Array(count), 1));
    g.setAttribute("shape", new THREE.BufferAttribute(new Float32Array(count), 1));
    g.setAttribute("region", new THREE.BufferAttribute(new Float32Array(count), 1));
    g.boundingSphere = new THREE.Sphere(new THREE.Vector3(), 3);
    return { geometry: g, from: new Float32Array(count * 3) };
  }, [count]);
  useEffect(() => () => geometry.dispose(), [geometry]);

  const settled = useRef(false);
  useEffect(() => {
    settled.current = false;
    const shape = geometry.getAttribute("shape") as THREE.BufferAttribute;
    (shape.array as Float32Array).set(styling.shapes);
    shape.needsUpdate = true;
  }, [styling, geometry]);
  useEffect(() => {
    const region = geometry.getAttribute("region") as THREE.BufferAttribute;
    const out = region.array as Float32Array;
    if (regions && regions.length === out.length) out.set(regions);
    else out.fill(-1);
    region.needsUpdate = true;
  }, [regions, geometry]);
  const shift = useRef({ pending: true, start: -1, placed: null as THREE.BufferGeometry | null });
  useEffect(() => {
    shift.current.pending = true;
  }, [positions, geometry]);
  const lastMix = useRef(-1);
  const focused = focus.point !== null || focus.region !== null;

  useFrame(({ size, gl, clock }, delta) => {
    const m = material.current;
    if (m) {
      m.uniforms.uScale!.value = size.height * gl.getPixelRatio() * POINT_SCALE;
      const optics = opticsRef.current;
      m.uniforms.uScan!.value = optics.scan;
      (m.uniforms.uScanOrigin!.value as THREE.Vector3).set(optics.scanOrigin[0], optics.scanOrigin[1], optics.scanOrigin[2]);
      if (focused) {
        m.uniforms.uPoint!.value = focus.point ?? -1;
        m.uniforms.uRegion!.value = focus.region ?? -1;
      }
      const dim = m.uniforms.uDim!;
      const goal = focused ? 1 : 0;
      dim.value = prefersReducedMotion() ? goal : dim.value + (goal - dim.value) * Math.min(1, delta * 9);
    }
    const attr = geometry.getAttribute("position") as THREE.BufferAttribute;
    const out = attr.array as Float32Array;
    const s = shift.current;
    if (s.pending) {
      s.pending = false;
      if (s.placed !== geometry || prefersReducedMotion()) {
        out.set(positions);
        attr.needsUpdate = true;
        s.placed = geometry;
        s.start = -1;
        lastMix.current = -1;
        liveRef.current = 1;
      } else {
        from.set(out);
        s.start = clock.elapsedTime;
        liveRef.current = 0;
      }
    }
    if (s.start >= 0) {
      const t = Math.min(1, (clock.elapsedTime - s.start) / SHIFT_SECONDS);
      const e = easeInOut(t);
      for (let i = 0; i < out.length; i++) out[i] = from[i]! + (positions[i]! - from[i]!) * e;
      attr.needsUpdate = true;
      liveRef.current = t;
      if (t >= 1) {
        s.start = -1;
        lastMix.current = -1;
      }
    } else if (morphTarget && morph && morph.current !== lastMix.current) {
      const e = easeInOut(morph.current);
      for (let i = 0; i < out.length; i++) out[i] = positions[i]! + (morphTarget[i]! - positions[i]!) * e;
      attr.needsUpdate = true;
      lastMix.current = morph.current;
    }
    if (settled.current) return;
    const k = prefersReducedMotion() ? 1 : Math.min(1, delta * 7);
    const tint = easeAttribute(geometry, "tint", styling.colors, k);
    const sized = easeAttribute(geometry, "size", styling.sizes, k);
    const alpha = easeAttribute(geometry, "alpha", styling.alphas, k);
    settled.current = !(tint || sized || alpha);
  });

  const uniforms = useMemo(
    () => ({
      uScale: { value: 10 },
      uGlow: { value: dark ? 0.28 : 0 },
      uScan: { value: -1 },
      uScanOrigin: { value: new THREE.Vector3() },
      uInk: { value: new THREE.Color(dark ? "#ffffff" : "#000000") },
      uRegion: { value: -1 },
      uPoint: { value: -1 },
      uDim: { value: 0 },
    }),
    [dark],
  );
  usePointPicking(geometry, uniforms.uScale, onHover, onSelect);

  return (
    <points geometry={geometry} raycast={() => null}>
      <shaderMaterial ref={material} vertexShader={vertexShader} fragmentShader={fragmentShader} uniforms={uniforms} transparent depthWrite={false} blending={dark ? THREE.AdditiveBlending : THREE.NormalBlending} />
    </points>
  );
}

function pointAt(positions: Float32Array, i: number): Vec3 {
  return [positions[i * 3]!, positions[i * 3 + 1]!, positions[i * 3 + 2]!];
}

function Links({ links, anchor, positions, dark }: { links: Link[]; anchor: Vec3; positions: Float32Array; dark: boolean }) {
  const { points, colors } = useMemo(() => {
    const points = new Float32Array(links.length * 6);
    const colors = new Float32Array(links.length * 6);
    links.forEach((l, i) => {
      points.set(anchor, i * 6);
      points.set(pointAt(positions, l.to), i * 6 + 3);
      for (let c = 0; c < 3; c++) {
        colors[i * 6 + c] = dark ? l.color[c]! * 0.12 * l.strength : 1 - (1 - l.color[c]!) * 0.2 * l.strength;
        colors[i * 6 + 3 + c] = dark ? l.color[c]! * l.strength : 1 - (1 - l.color[c]!) * l.strength;
      }
    });
    return { points, colors };
  }, [links, anchor, positions, dark]);
  return <FatLines points={points} colors={colors} width={1.5} dark={dark} />;
}

function Sweep({ scan, opticsRef, color }: { scan: Scan | null; opticsRef: RefObject<Optics>; color: string }) {
  const ring = useRef<THREE.Mesh>(null);
  const started = useRef<number | null>(null);
  const key = scan?.key;
  useEffect(() => {
    started.current = null;
  }, [key]);
  useFrame(({ clock, camera }) => {
    const mesh = ring.current;
    if (!mesh) return;
    mesh.visible = !!scan;
    const optics = opticsRef.current;
    if (!scan) {
      optics.scan = -1;
      return;
    }
    started.current ??= clock.elapsedTime;
    const raw = prefersReducedMotion() ? 2 : (clock.elapsedTime - started.current) / 1.2;
    const t = Math.min(raw, 1);
    const radius = scan.radius * (1 - (1 - t) ** 2);
    optics.scan = raw >= 1 ? -1 : radius;
    optics.scanOrigin = scan.origin;
    mesh.position.set(scan.origin[0], scan.origin[1], scan.origin[2]);
    mesh.quaternion.copy(camera.quaternion);
    mesh.scale.setScalar(Math.max(radius, 0.001));
    (mesh.material as THREE.MeshBasicMaterial).opacity = 0.55 - 0.3 * Math.min(1, Math.max(0, raw - 1));
  });
  return (
    <mesh ref={ring} visible={false} raycast={() => null}>
      <ringGeometry args={[0.992, 1, 160]} />
      <meshBasicMaterial color={color} transparent opacity={0.5} depthWrite={false} depthTest={false} side={THREE.DoubleSide} />
    </mesh>
  );
}

function Paper({ color }: { color: string }) {
  const gl = useThree((s) => s.gl);
  useEffect(() => {
    gl.setClearColor(color, 1);
    return () => gl.setClearColor(0x000000, 0);
  }, [gl, color]);
  return null;
}

function Beam({ anchor, dark }: { anchor: Vec3; dark: boolean }) {
  const group = useRef<THREE.Group>(null);
  const born = useRef<number | null>(null);
  const geometry = useMemo(() => {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(new Float32Array([0, 1.9, 0, 0, 0, 0]), 3));
    g.setAttribute("color", new THREE.BufferAttribute(new Float32Array([0, 0, 0, 1, 1, 1]), 3));
    return g;
  }, []);
  useEffect(() => () => geometry.dispose(), [geometry]);
  useEffect(() => {
    born.current = null;
  }, [anchor]);
  useFrame(({ clock }) => {
    const g = group.current;
    if (!g) return;
    born.current ??= clock.elapsedTime;
    const t = prefersReducedMotion() ? 1 : Math.min(1, (clock.elapsedTime - born.current) / 0.7);
    const grow = 1 - (1 - t) ** 3;
    g.position.set(anchor[0], anchor[1] + 1.9 * (1 - grow), anchor[2]);
    g.scale.set(1, Math.max(grow, 0.001), 1);
  });
  return (
    <group ref={group}>
      <lineSegments geometry={geometry} raycast={() => null}>
        {dark ? (
          <lineBasicMaterial vertexColors transparent opacity={0.9} blending={THREE.AdditiveBlending} depthWrite={false} />
        ) : (
          <lineBasicMaterial color="#000000" transparent opacity={0.55} depthWrite={false} />
        )}
      </lineSegments>
    </group>
  );
}

function Marker({ position, color, pulse, radius = 0.04 }: { position: Vec3; color: string; pulse?: boolean; radius?: number }) {
  const ring = useRef<THREE.Mesh>(null);
  useFrame(({ clock, camera }) => {
    const r = ring.current;
    if (!r) return;
    r.quaternion.copy(camera.quaternion);
    const s = pulse && !prefersReducedMotion() ? 1 + Math.sin(clock.elapsedTime * 3) * 0.18 : 1;
    r.scale.setScalar(s);
  });
  return (
    <mesh ref={ring} position={position} raycast={() => null}>
      <ringGeometry args={[radius * 0.8, radius, 48]} />
      <meshBasicMaterial color={color} transparent opacity={0.9} depthWrite={false} side={THREE.DoubleSide} />
    </mesh>
  );
}

const DIRECTIONS = fibonacciSphere(240);

function edgesOf(geometry: THREE.BufferGeometry): Float32Array {
  const edges = new THREE.EdgesGeometry(geometry, 1);
  const out = (edges.getAttribute("position") as THREE.BufferAttribute).array as Float32Array;
  edges.dispose();
  geometry.dispose();
  return out;
}

const LATTICE = edgesOf(new THREE.IcosahedronGeometry(1, 3));
const CELL = edgesOf(new THREE.IcosahedronGeometry(1, 1));

function useColoured(positions: Float32Array, colors: Float32Array) {
  const geometry = useMemo(() => {
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(positions, 3));
    g.setAttribute("color", new THREE.BufferAttribute(colors, 3));
    return g;
  }, [positions, colors]);
  useEffect(() => () => geometry.dispose(), [geometry]);
  return geometry;
}

function Envelope({ positions, styling, ink, dark }: { positions: Float32Array; styling: Styling; ink: THREE.Color; dark: boolean }) {
  const shape = useMemo(() => cloudEnvelope(positions, DIRECTIONS), [positions]);
  const lattice = useMemo(() => {
    const pos = new Float32Array(LATTICE.length);
    const col = new Float32Array(LATTICE.length);
    const tone = [ink.r, ink.g, ink.b].map((c) => shade(c, dark ? 0.045 : 0.08, dark));
    for (let i = 0; i < LATTICE.length; i++) {
      pos[i] = shape.centre[i % 3]! + LATTICE[i]! * shape.radius;
      col[i] = tone[i % 3]!;
    }
    return { pos, col };
  }, [shape, ink, dark]);
  const spikes = useMemo(() => {
    const bins = shape.counts.length;
    const tint = new Float32Array(bins * 3);
    const lit = new Float32Array(bins);
    for (let i = 0; i < shape.bins.length; i++) {
      const b = shape.bins[i]!;
      const a = styling.alphas[i] ?? 0;
      for (let c = 0; c < 3; c++) tint[b * 3 + c]! += (styling.colors[i * 3 + c] ?? 0) * a;
      lit[b]! += a;
    }
    const peak = Math.max(1, ...shape.counts);
    const rays: number[] = [];
    const rayCol: number[] = [];
    const tips: number[] = [];
    const tipCol: number[] = [];
    for (let d = 0; d < bins; d++) {
      const count = shape.counts[d]!;
      if (!count) continue;
      const level = lit[d]! / count;
      const rgb = [0, 1, 2].map((c) => (lit[d]! > 0 ? tint[d * 3 + c]! / lit[d]! : 0));
      const base = shape.radius * 1.03;
      const tip = base + 0.02 + 0.22 * (count / peak);
      const at = (r: number) => [0, 1, 2].map((c) => shape.centre[c]! + DIRECTIONS[d * 3 + c]! * r);
      rays.push(...at(base), ...at(tip));
      rayCol.push(...rgb.map((c) => shade(c, 0.08 + 0.2 * level, dark)), ...rgb.map((c) => shade(c, 0.3 + 0.7 * level, dark)));
      tips.push(...at(tip));
      tipCol.push(...rgb.map((c) => shade(c, 0.4 + 0.6 * level, dark)));
    }
    return { rays: Float32Array.from(rays), rayCol: Float32Array.from(rayCol), tips: Float32Array.from(tips), tipCol: Float32Array.from(tipCol) };
  }, [shape, styling, dark]);
  const shell = useColoured(lattice.pos, lattice.col);
  const rays = useColoured(spikes.rays, spikes.rayCol);
  const tips = useColoured(spikes.tips, spikes.tipCol);
  const blend = inkBlend(dark);
  return (
    <group>
      <lineSegments geometry={shell} raycast={() => null}>
        <lineBasicMaterial vertexColors transparent depthWrite={false} {...blend} />
      </lineSegments>
      <lineSegments geometry={rays} raycast={() => null}>
        <lineBasicMaterial vertexColors transparent depthWrite={false} {...blend} />
      </lineSegments>
      <points geometry={tips} raycast={() => null}>
        <pointsMaterial vertexColors size={2.5} sizeAttenuation={false} transparent depthWrite={false} {...blend} />
      </points>
    </group>
  );
}

function Cells({ cells, dark }: { cells: CellShell[]; dark: boolean }) {
  const { positions, colors } = useMemo(() => {
    const positions = new Float32Array(cells.length * CELL.length);
    const colors = new Float32Array(cells.length * CELL.length);
    cells.forEach((cell, k) => {
      for (let i = 0; i < CELL.length; i++) {
        positions[k * CELL.length + i] = cell.centre[i % 3]! + CELL[i]! * cell.radius;
        colors[k * CELL.length + i] = shade(cell.color[i % 3]!, cell.weight, dark);
      }
    });
    return { positions, colors };
  }, [cells, dark]);
  const geometry = useColoured(positions, colors);
  return (
    <lineSegments geometry={geometry} raycast={() => null}>
      <lineBasicMaterial vertexColors transparent depthWrite={false} {...inkBlend(dark)} />
    </lineSegments>
  );
}

const PILLAR_WIDTH = 0.055;
const pillarHeight = (p: Pillar) => 0.04 + p.missRate * 1.1;

function Skyline({
  pillars,
  focus,
  ink,
  dark,
  onHover,
  onPick,
}: {
  pillars: Pillar[];
  focus: number | null;
  ink: string;
  dark: boolean;
  onHover?: SceneProps["onPillarHover"];
  onPick?: SceneProps["onPillarPick"];
}) {
  const mesh = useRef<THREE.InstancedMesh>(null);
  const [hovered, setHovered] = useState<number | null>(null);
  const edges = useMemo(() => {
    const pts: number[] = [];
    const h = PILLAR_WIDTH / 2;
    for (const p of pillars) {
      const [x, z] = p.base;
      const y0 = -EDGE;
      const y1 = y0 + pillarHeight(p);
      const corners: [number, number][] = [
        [x - h, z - h],
        [x + h, z - h],
        [x + h, z + h],
        [x - h, z + h],
      ];
      corners.forEach(([ax, az], i) => {
        const [bx, bz] = corners[(i + 1) % 4]!;
        pts.push(ax, y0, az, bx, y0, bz, ax, y1, az, bx, y1, bz, ax, y0, az, ax, y1, az);
      });
      pts.push(x, y1, z, ...p.centroid);
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(pts), 3));
    return g;
  }, [pillars]);
  useEffect(() => () => edges.dispose(), [edges]);

  useLayoutEffect(() => {
    const m = mesh.current;
    if (!m) return;
    const t = new THREE.Object3D();
    const colour = new THREE.Color();
    pillars.forEach((p, i) => {
      const height = pillarHeight(p);
      t.position.set(p.base[0], -EDGE + height / 2, p.base[1]);
      t.scale.set(PILLAR_WIDTH, height, PILLAR_WIDTH);
      t.updateMatrix();
      m.setMatrixAt(i, t.matrix);
      const lit = p.id === focus || i === hovered;
      m.setColorAt(i, dark ? colour.set(ink).multiplyScalar(lit ? 0.55 : 0.08 + p.missRate * 0.22) : colour.setScalar(lit ? 0.15 : 0.85 - p.missRate * 0.45));
    });
    m.instanceMatrix.needsUpdate = true;
    if (m.instanceColor) m.instanceColor.needsUpdate = true;
  }, [pillars, focus, hovered, ink, dark]);

  return (
    <group>
      <lineSegments geometry={edges} raycast={() => null}>
        <lineBasicMaterial color={ink} transparent opacity={0.45} depthWrite={false} />
      </lineSegments>
      <instancedMesh
        key={pillars.length}
        ref={mesh}
        args={[undefined, undefined, pillars.length]}
        onPointerMove={(e: ThreeEvent<PointerEvent>) => {
          e.stopPropagation();
          const i = e.instanceId ?? null;
          setHovered(i);
          onHover?.(i === null ? null : (pillars[i] ?? null), e.nativeEvent.offsetX, e.nativeEvent.offsetY);
        }}
        onPointerOut={() => {
          setHovered(null);
          onHover?.(null, 0, 0);
        }}
        onClick={(e: ThreeEvent<MouseEvent>) => {
          e.stopPropagation();
          const p = e.instanceId !== undefined ? pillars[e.instanceId] : undefined;
          if (p) onPick?.(p);
        }}
      >
        <boxGeometry />
        <meshBasicMaterial transparent opacity={dark ? 0.9 : 0.55} depthWrite={false} blending={dark ? THREE.AdditiveBlending : THREE.NormalBlending} />
      </instancedMesh>
    </group>
  );
}

function Projector({ at, layerRef, liveRef }: { at: Vec3 | null; layerRef: RefObject<HTMLDivElement | null>; liveRef: RefObject<number> }) {
  const v = useMemo(() => new THREE.Vector3(), []);
  const last = useRef({ x: Number.NaN, y: Number.NaN, visible: false });
  useFrame(({ camera, size }) => {
    const node = layerRef.current;
    if (!node) return;
    const seen = last.current;
    let visible = false;
    if (at && liveRef.current >= 1) {
      v.set(at[0], at[1], at[2]).project(camera);
      visible = v.z < 1 && Math.abs(v.x) < 1.1 && Math.abs(v.y) < 1.1;
      const x = Math.round(((v.x + 1) / 2) * size.width);
      const y = Math.round(((1 - v.y) / 2) * size.height);
      if (visible && (x !== seen.x || y !== seen.y)) {
        seen.x = x;
        seen.y = y;
        node.style.transform = `translate(${x}px, ${y}px)`;
      }
    }
    if (visible !== seen.visible) {
      seen.visible = visible;
      node.style.opacity = visible ? "1" : "0";
    }
  });
  return null;
}

function KeepDrawing() {
  const invalidate = useThree((s) => s.invalidate);
  useEffect(() => invalidate(), [invalidate]);
  useFrame(() => invalidate());
  return null;
}

const ARCS = [0, 90, 180, 270];

function Reticle() {
  return (
    <svg viewBox="-60 -60 120 120" className="animate-lock absolute -left-[60px] -top-[60px] size-[120px] overflow-visible text-fg" aria-hidden>
      <g className="origin-center animate-[spin_9s_linear_infinite]" fill="none" stroke="currentColor" strokeWidth="1">
        {ARCS.map((a) => (
          <path key={a} d="M 0 -30 A 30 30 0 0 1 21.2 -21.2" transform={`rotate(${a})`} opacity="0.85" />
        ))}
      </g>
      <circle r="42" className="origin-center animate-[spin_14s_linear_infinite_reverse]" fill="none" stroke="currentColor" strokeWidth="0.75" strokeDasharray="2 6" opacity="0.45" />
      <path d="M -16 0 H -8 M 8 0 H 16 M 0 -16 V -8 M 0 8 V 16" stroke="currentColor" strokeWidth="1" />
    </svg>
  );
}

function CoreGauge({ arcs, busy, open }: Core) {
  return (
    <svg viewBox="-70 -70 140 140" className="animate-lock absolute -left-[70px] -top-[70px] size-[140px] overflow-visible text-fg" aria-hidden fill="none" stroke="currentColor">
      <circle r="20" strokeWidth="1" strokeDasharray={open ? "3 5" : undefined} opacity={open ? 0.6 : 0.9} />
      {arcs.map((value, i) => (
        <g key={i} transform="rotate(-90)">
          <circle r={28 + i * 7} strokeWidth="0.75" opacity="0.18" />
          <circle
            r={28 + i * 7}
            strokeWidth={i === 0 ? 2 : 1.25}
            pathLength={1}
            strokeDasharray={`${Math.max(0, Math.min(1, value))} 1`}
            className="transition-[stroke-dasharray] duration-700"
          />
        </g>
      ))}
      <circle r="52" strokeWidth="0.75" strokeDasharray="1 5" opacity={busy ? 0.8 : 0.3} className={busy ? "origin-center animate-[spin_6s_linear_infinite]" : undefined} />
      <path d="M -64 0 H -56 M 56 0 H 64 M 0 -64 V -56 M 0 56 V 64" strokeWidth="1" opacity="0.7" />
    </svg>
  );
}

interface Nudge {
  theta: number;
  phi: number;
  zoom: number;
  interrupted: boolean;
}

const KEYS: Record<string, Partial<Nudge>> = {
  ArrowLeft: { theta: -1 },
  ArrowRight: { theta: 1 },
  ArrowUp: { phi: -1 },
  ArrowDown: { phi: 1 },
  "+": { zoom: -1 },
  "=": { zoom: -1 },
  "-": { zoom: 1 },
  _: { zoom: 1 },
};

const still = (): Nudge => ({ theta: 0, phi: 0, zoom: 0, interrupted: false });

function Controls({
  target,
  autoRotate,
  home,
  resetKey,
  nudgeRef,
}: {
  target: Vec3 | null;
  autoRotate: boolean;
  home: Vec3;
  resetKey: number;
  nudgeRef: RefObject<Nudge>;
}) {
  const controls = useRef<OrbitControls | null>(null);
  const homing = useRef(true);
  const { camera, gl } = useThree();
  const [hx, hy, hz] = home;
  useEffect(() => {
    homing.current = true;
  }, [resetKey, hx, hy, hz]);

  useEffect(() => {
    const c = new OrbitControls(camera, gl.domElement);
    c.enableDamping = true;
    c.dampingFactor = 0.08;
    c.minDistance = 0.4;
    c.maxDistance = 8;
    c.rotateSpeed = 0.6;
    c.autoRotateSpeed = 0.35;
    const stopHoming = () => (homing.current = false);
    c.addEventListener("start", stopHoming);
    controls.current = c;
    return () => {
      c.removeEventListener("start", stopHoming);
      c.dispose();
      controls.current = null;
    };
  }, [camera, gl]);

  const goal = useMemo(() => new THREE.Vector3(), []);
  const homeAt = useMemo(() => new THREE.Vector3(), []);

  useFrame((state) => {
    const c = controls.current;
    if (!c) return;
    const n = nudgeRef.current;
    if (n.interrupted) homing.current = false;
    if (n.theta || n.phi || n.zoom) {
      const from = new THREE.Spherical().setFromVector3(state.camera.position.clone().sub(c.target));
      const to = new THREE.Spherical(
        THREE.MathUtils.clamp(from.radius * 0.85 ** -n.zoom, c.minDistance, c.maxDistance),
        THREE.MathUtils.clamp(from.phi + n.phi, 0.12, Math.PI - 0.12),
        from.theta + n.theta,
      );
      state.camera.position.copy(c.target).add(new THREE.Vector3().setFromSpherical(to));
    }
    if (n.interrupted || n.theta || n.phi || n.zoom) nudgeRef.current = still();
    if (homing.current) {
      homeAt.set(hx, hy, hz);
      const k = prefersReducedMotion() ? 1 : 0.05;
      state.camera.position.lerp(homeAt, k);
      if (state.camera.position.distanceTo(homeAt) < 0.005) homing.current = false;
    }
    c.autoRotate = autoRotate && !homing.current && !prefersReducedMotion();
    const aim = target ?? ORIGIN;
    goal.set(aim[0], aim[1], aim[2]);
    c.target.lerp(goal, 0.06);
    c.update();
  });
  return null;
}

export function Scene(props: SceneProps) {
  const home = props.home ?? HOME;
  const ink = props.dark ? "#ffffff" : "#000000";
  const selectedAt = props.selected !== null ? pointAt(props.positions, props.selected) : null;
  const hoveredAt = props.hovered != null && props.hovered !== props.selected ? pointAt(props.positions, props.hovered) : null;
  const start: Vec3 = prefersReducedMotion() ? home : [home[0] * 2.2 + 1.2, home[1] + 1.6, home[2] * 2.2];
  const [quality, setQuality] = useState<Quality>(2);
  const bloom = props.dark && quality > 0;
  const onQuality = props.onQuality;
  useEffect(() => onQuality?.(`${QUALITY_LABEL[quality]}${bloom ? " · bloom" : ""}`), [onQuality, quality, bloom]);
  const reticleLayer = useRef<HTMLDivElement>(null);
  const coreLayer = useRef<HTMLDivElement>(null);
  const optics = useRef<Optics>({ scan: -1, scanOrigin: ORIGIN });
  const live = useRef(1);
  const tagLayer = useRef<HTMLDivElement>(null);
  const tags = props.tags ?? [];
  const radii = useMemo(() => (props.rings ?? []).map((r) => r.radius), [props.rings]);
  const nudgeRef = useRef<Nudge>(still());
  const inkColor = useMemo(() => new THREE.Color(ink), [ink]);
  const threads = props.threads;
  const pairs = useMemo(() => (threads ? documentThreads(threads.documents, threads.starts) : null), [threads]);
  const pointed = props.hovered ?? props.selected;
  const threadFocus = threads && pointed != null ? (threads.documents[pointed] ?? null) : null;
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = KEYS[e.key];
    if (!step) return;
    e.preventDefault();
    const scale = e.shiftKey ? 0.35 : 0.12;
    const n = nudgeRef.current;
    nudgeRef.current = {
      theta: n.theta + (step.theta ?? 0) * scale,
      phi: n.phi + (step.phi ?? 0) * scale,
      zoom: n.zoom + (step.zoom ?? 0),
      interrupted: true,
    };
  };
  return (
    <>
      <Canvas
        flat={!props.dark}
        frameloop="demand"
        tabIndex={0}
        onKeyDown={onKeyDown}
        camera={{ position: start, fov: 50, near: 0.01, far: 50 }}
        dpr={DPR_RANGE[quality]}
        gl={{ antialias: true, alpha: true, powerPreference: "high-performance" }}
        aria-label="Three-dimensional map of every chunk in the index. Drag or use the arrow keys to orbit, plus and minus to zoom."
      >
        {(props.awake ?? true) && <KeepDrawing />}
        {!props.dark && <Paper color="#ffffff" />}
        <Settled live={live}>
          {props.envelope && <Envelope positions={props.positions} styling={props.styling} ink={inkColor} dark={props.dark} />}
          {props.cells && props.cells.length > 0 && <Cells cells={props.cells} dark={props.dark} />}
          {threads && pairs && (
            <Threads positions={props.positions} styling={props.styling} pairs={pairs} documents={threads.documents} focus={threadFocus} regions={props.regions} region={props.focus?.region ?? null} ink={inkColor} dark={props.dark} />
          )}
          {radii.length > 0 && <Rings radii={radii} ink={ink} />}
        </Settled>
        <Cloud {...props} opticsRef={optics} liveRef={live} />
        {props.pillars && props.pillars.length > 0 && (
          <Skyline pillars={props.pillars} focus={props.focusPillar ?? null} ink={ink} dark={props.dark} onHover={props.onPillarHover} onPick={props.onPillarPick} />
        )}
        <Sweep scan={props.scan ?? null} opticsRef={optics} color={ink} />
        <Settled live={live}>
          {props.anchor && props.links.length > 0 && <Links links={props.links} anchor={props.anchor} positions={props.positions} dark={props.dark} />}
          {props.anchor && <Beam anchor={props.anchor} dark={props.dark} />}
          {props.anchor && quality > 0 && <LinkPulses links={props.links} anchor={props.anchor} positions={props.positions} dark={props.dark} flow={props.flow ?? "out"} />}
          {props.anchor && !props.core && <Marker position={props.anchor} color={ink} pulse />}
          {selectedAt && !props.reticle && <Marker position={selectedAt} color={ink} radius={0.05} />}
          {hoveredAt && <Marker position={hoveredAt} color={ink} radius={0.028} />}
        </Settled>
        <Controls target={selectedAt ?? props.anchor} autoRotate={props.autoRotate} home={home} resetKey={props.resetKey ?? 0} nudgeRef={nudgeRef} />
        <Projector at={props.reticle ? selectedAt : null} layerRef={reticleLayer} liveRef={live} />
        <Projector at={props.core ? props.anchor : null} layerRef={coreLayer} liveRef={live} />
        {tags.length > 0 && <TagProjector tags={tags} layerRef={tagLayer} live={live} />}
        <AdaptiveQuality quality={quality} onChange={setQuality} />
        {bloom && <Bloom samples={quality === 2 ? 2 : 0} />}
      </Canvas>
      {tags.length > 0 && <TagLayer tags={tags} layerRef={tagLayer} />}
      <div ref={coreLayer} className="pointer-events-none absolute left-0 top-0 z-[4] opacity-0" aria-hidden>
        {props.core && props.anchor && <CoreGauge {...props.core} />}
      </div>
      <div ref={reticleLayer} className="pointer-events-none absolute left-0 top-0 z-[5] opacity-0" aria-hidden>
        {props.reticle && selectedAt && <Reticle key={props.selected} />}
      </div>
    </>
  );
}
