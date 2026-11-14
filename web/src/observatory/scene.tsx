import { Canvas, useFrame, useThree, type ThreeEvent } from "@react-three/fiber";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { AdaptiveQuality, Bloom } from "./effects";
import type { Pillar } from "./geometry";
import { QUALITY_LABEL, type Link, type Quality, type Styling } from "./model";
import { Dendrites, LinkPulses, Signals } from "./neural";
import { prefersReducedMotion } from "./palette";
import { useSynapses } from "./synapses";
import { usePointPicking } from "./picking";

type Vec3 = [number, number, number];

const HOME: Vec3 = [0, 0.35, 2.7];
const EDGE = 1.2;

const vertexShader = `
attribute float size;
attribute float alpha;
attribute vec3 tint;
uniform float uScale;
varying vec3 vTint;
varying float vAlpha;
varying float vFog;
void main() {
  vTint = tint;
  vAlpha = alpha;
  vec4 mv = modelViewMatrix * vec4(position, 1.0);
  float centre = -(modelViewMatrix * vec4(0.0, 0.0, 0.0, 1.0)).z;
  vFog = 1.0 - smoothstep(-0.7, 1.3, -mv.z - centre) * 0.62;
  gl_PointSize = clamp(size * uScale / -mv.z, 1.5, 64.0);
  gl_Position = projectionMatrix * mv;
}`;

const fragmentShader = `
uniform float uGlow;
varying vec3 vTint;
varying float vAlpha;
varying float vFog;
void main() {
  vec2 c = gl_PointCoord - 0.5;
  float d = length(c);
  if (d > 0.5) discard;
  float core = smoothstep(0.24, 0.06, d);
  float halo = exp(-d * d * 22.0) * uGlow;
  float membrane = smoothstep(0.36, 0.41, d) * smoothstep(0.48, 0.42, d) * 0.28;
  float a = clamp(core + halo + membrane, 0.0, 1.0) * vAlpha * vFog;
  gl_FragColor = vec4(vTint * (0.85 + core * 0.4), a);
}`;

export interface SceneProps {
  positions: Float32Array;
  morphTarget?: Float32Array | null;
  morph?: RefObject<number>;
  styling: Styling;
  links: Link[];
  anchor: Vec3 | null;
  selected: number | null;
  hovered?: number | null;
  dark: boolean;
  labels: { position: Vec3; text: string }[];
  labelLayer: RefObject<HTMLDivElement | null>;
  autoRotate: boolean;
  frame?: boolean;
  neighbours?: boolean;
  signals?: boolean;
  home?: Vec3;
  resetKey?: number;
  reticle?: { title: string; lines: string[] } | null;
  pillars?: Pillar[];
  focusPillar?: number | null;
  onPillarHover?: (pillar: Pillar | null, x: number, y: number) => void;
  onPillarPick?: (pillar: Pillar) => void;
  onQuality?: (label: string) => void;
  onHover: (index: number | null, x: number, y: number) => void;
  onSelect: (index: number | null) => void;
}

function Cloud({ positions, morphTarget, morph, styling, dark, onHover, onSelect }: SceneProps) {
  const material = useRef<THREE.ShaderMaterial>(null);
  const geometry = useMemo(() => {
    const g = new THREE.BufferGeometry();
    const n = positions.length / 3;
    g.setAttribute("position", new THREE.BufferAttribute(positions.slice(), 3));
    g.setAttribute("tint", new THREE.BufferAttribute(new Float32Array(n * 3), 3));
    g.setAttribute("size", new THREE.BufferAttribute(new Float32Array(n), 1));
    g.setAttribute("alpha", new THREE.BufferAttribute(new Float32Array(n), 1));
    g.boundingSphere = new THREE.Sphere(new THREE.Vector3(), 2);
    return g;
  }, [positions]);
  useEffect(() => () => geometry.dispose(), [geometry]);

  const settled = useRef(false);
  useEffect(() => {
    settled.current = false;
  }, [styling, geometry]);
  const lastMix = useRef(-1);

  useFrame(({ size, gl }, delta) => {
    const m = material.current;
    if (m) m.uniforms.uScale!.value = size.height * gl.getPixelRatio() * 0.018;
    if (morphTarget && morph && morph.current !== lastMix.current) {
      const t = morph.current;
      const e = t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2;
      const attr = geometry.getAttribute("position") as THREE.BufferAttribute;
      const out = attr.array as Float32Array;
      for (let i = 0; i < out.length; i++) out[i] = positions[i]! + (morphTarget[i]! - positions[i]!) * e;
      attr.needsUpdate = true;
      lastMix.current = t;
    }
    if (settled.current) return;
    const k = prefersReducedMotion() ? 1 : Math.min(1, delta * 7);
    let moving = false;
    const ease = (name: string, target: Float32Array) => {
      const attr = geometry.getAttribute(name) as THREE.BufferAttribute;
      const cur = attr.array as Float32Array;
      for (let i = 0; i < cur.length; i++) {
        const d = target[i]! - cur[i]!;
        if (Math.abs(d) > 0.002) {
          cur[i] = cur[i]! + d * k;
          moving = true;
        } else cur[i] = target[i]!;
      }
      attr.needsUpdate = true;
    };
    ease("tint", styling.colors);
    ease("size", styling.sizes);
    ease("alpha", styling.alphas);
    settled.current = !moving;
  });

  const uniforms = useMemo(() => ({ uScale: { value: 10 }, uGlow: { value: dark ? 0.6 : 0.16 } }), [dark]);
  usePointPicking(geometry, uniforms.uScale, onHover, onSelect);

  return (
    <points geometry={geometry} raycast={() => null}>
      <shaderMaterial
        ref={material}
        vertexShader={vertexShader}
        fragmentShader={fragmentShader}
        uniforms={uniforms}
        transparent
        depthWrite={false}
        blending={dark ? THREE.AdditiveBlending : THREE.NormalBlending}
      />
    </points>
  );
}

function pointAt(positions: Float32Array, i: number): Vec3 {
  return [positions[i * 3]!, positions[i * 3 + 1]!, positions[i * 3 + 2]!];
}

function Links({ links, anchor, positions, dark }: { links: Link[]; anchor: Vec3 | null; positions: Float32Array; dark: boolean }) {
  const geometry = useMemo(() => {
    const g = new THREE.BufferGeometry();
    if (!anchor) return g;
    const pos = new Float32Array(links.length * 6);
    const col = new Float32Array(links.length * 6);
    links.forEach((l, i) => {
      pos.set(anchor, i * 6);
      pos.set(pointAt(positions, l.to), i * 6 + 3);
      col.set(l.color.map((c) => c * 0.15), i * 6);
      col.set(l.color.map((c) => c * l.strength), i * 6 + 3);
    });
    g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    g.setAttribute("color", new THREE.BufferAttribute(col, 3));
    return g;
  }, [links, anchor, positions]);
  useEffect(() => () => geometry.dispose(), [geometry]);
  return (
    <lineSegments geometry={geometry} raycast={() => null}>
      <lineBasicMaterial vertexColors transparent opacity={0.75} blending={dark ? THREE.AdditiveBlending : THREE.NormalBlending} depthWrite={false} />
    </lineSegments>
  );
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

function Frame({ color }: { color: string }) {
  const geometry = useMemo(() => {
    const pts: number[] = [];
    const k = 0.16;
    for (const x of [-EDGE, EDGE])
      for (const y of [-EDGE, EDGE])
        for (const z of [-EDGE, EDGE]) {
          pts.push(x, y, z, x - Math.sign(x) * k, y, z);
          pts.push(x, y, z, x, y - Math.sign(y) * k, z);
          pts.push(x, y, z, x, y, z - Math.sign(z) * k);
        }
    const r = 1.5;
    for (let i = 0; i < 120; i++) {
      const a0 = (i / 120) * Math.PI * 2;
      const a1 = ((i + 1) / 120) * Math.PI * 2;
      pts.push(Math.cos(a0) * r, -EDGE, Math.sin(a0) * r, Math.cos(a1) * r, -EDGE, Math.sin(a1) * r);
      const len = i % 10 === 0 ? 0.1 : 0.035;
      pts.push(Math.cos(a0) * r, -EDGE, Math.sin(a0) * r, Math.cos(a0) * (r + len), -EDGE, Math.sin(a0) * (r + len));
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(pts), 3));
    return g;
  }, []);
  useEffect(() => () => geometry.dispose(), [geometry]);
  return (
    <lineSegments geometry={geometry} raycast={() => null}>
      <lineBasicMaterial color={color} transparent opacity={0.2} depthWrite={false} />
    </lineSegments>
  );
}

function Network({ positions, styling, dark, signals }: { positions: Float32Array; styling: Styling; dark: boolean; signals: number }) {
  const { pairs, edges } = useSynapses(positions, styling);
  return (
    <>
      <Dendrites positions={positions} styling={styling} pairs={pairs} dark={dark} />
      {signals > 0 && <Signals positions={positions} pairs={pairs} edges={edges} dark={dark} count={signals} />}
    </>
  );
}

const PILLAR_WIDTH = 0.055;
const pillarHeight = (p: Pillar) => 0.04 + p.missRate * 1.1;

function Skyline({
  pillars,
  focus,
  ink,
  onHover,
  onPick,
}: {
  pillars: Pillar[];
  focus: number | null;
  ink: string;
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
      m.setColorAt(i, colour.set(ink).multiplyScalar(lit ? 0.55 : 0.08 + p.missRate * 0.22));
    });
    m.instanceMatrix.needsUpdate = true;
    if (m.instanceColor) m.instanceColor.needsUpdate = true;
  }, [pillars, focus, hovered, ink]);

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
        <meshBasicMaterial transparent opacity={0.9} depthWrite={false} blending={THREE.AdditiveBlending} />
      </instancedMesh>
    </group>
  );
}

function ReticleProjector({ at, layerRef }: { at: Vec3 | null; layerRef: RefObject<HTMLDivElement | null> }) {
  const v = useMemo(() => new THREE.Vector3(), []);
  useFrame(({ camera, size }) => {
    const node = layerRef.current;
    if (!node) return;
    if (!at) {
      node.style.opacity = "0";
      return;
    }
    v.set(...at).project(camera);
    const visible = v.z < 1 && Math.abs(v.x) < 1.1 && Math.abs(v.y) < 1.1;
    node.style.opacity = visible ? "1" : "0";
    node.style.transform = `translate(${((v.x + 1) / 2) * size.width}px, ${((1 - v.y) / 2) * size.height}px)`;
  });
  return null;
}

const ARCS = [0, 90, 180, 270];

function Reticle({ title, lines }: { title: string; lines: string[] }) {
  return (
    <div className="animate-lock relative">
      <svg viewBox="-60 -60 120 120" className="absolute -left-[60px] -top-[60px] size-[120px] overflow-visible text-fg" aria-hidden>
        <g className="origin-center animate-[spin_9s_linear_infinite]" fill="none" stroke="currentColor" strokeWidth="1">
          {ARCS.map((a) => (
            <path key={a} d="M 0 -30 A 30 30 0 0 1 21.2 -21.2" transform={`rotate(${a})`} opacity="0.85" />
          ))}
        </g>
        <circle r="42" className="origin-center animate-[spin_14s_linear_infinite_reverse]" fill="none" stroke="currentColor" strokeWidth="0.75" strokeDasharray="2 6" opacity="0.45" />
        <path d="M -16 0 H -8 M 8 0 H 16 M 0 -16 V -8 M 0 8 V 16" stroke="currentColor" strokeWidth="1" />
        <path d="M -50 -40 V -50 H -40 M 40 -50 H 50 V -40 M 50 40 V 50 H 40 M -40 50 H -50 V 40" stroke="currentColor" strokeWidth="1" fill="none" opacity="0.7" />
      </svg>
      <div className="absolute left-[58px] top-[-46px] w-56 border-l border-fg/60 bg-bg/75 px-2 py-1 backdrop-blur-sm">
        <div className="truncate text-xs font-medium text-fg">{title}</div>
        {lines.map((l) => (
          <div key={l} className="label-mono truncate">
            {l}
          </div>
        ))}
      </div>
    </div>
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
  const lastReset = useRef(resetKey);
  const { camera, gl } = useThree();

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
    if (resetKey !== lastReset.current) {
      lastReset.current = resetKey;
      homing.current = true;
    }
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
      homeAt.set(...home);
      const k = prefersReducedMotion() ? 1 : 0.05;
      state.camera.position.lerp(homeAt, k);
      if (state.camera.position.distanceTo(homeAt) < 0.005) homing.current = false;
    }
    c.autoRotate = autoRotate && !homing.current && !prefersReducedMotion();
    goal.set(...(target ?? [0, 0, 0]));
    c.target.lerp(goal, 0.06);
    c.update();
  });
  return null;
}

function LabelProjector({ labels, layer }: { labels: SceneProps["labels"]; layer: RefObject<HTMLDivElement | null> }) {
  const v = useMemo(() => new THREE.Vector3(), []);
  useFrame(({ camera, size }) => {
    const nodes = layer.current?.children;
    if (!nodes) return;
    labels.forEach((l, i) => {
      const node = nodes[i] as HTMLElement | undefined;
      if (!node) return;
      v.set(...l.position).project(camera);
      const visible = v.z < 1 && Math.abs(v.x) < 1.05 && Math.abs(v.y) < 1.05;
      node.style.opacity = visible ? String(Math.max(0.25, 1 - Math.max(0, v.z - 0.9) * 8)) : "0";
      node.style.transform = `translate(${((v.x + 1) / 2) * size.width}px, ${((1 - v.y) / 2) * size.height}px) translate(-50%, -140%)`;
    });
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
  const nudgeRef = useRef<Nudge>(still());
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
        tabIndex={0}
        onKeyDown={onKeyDown}
        camera={{ position: start, fov: 50, near: 0.01, far: 50 }}
        dpr={quality === 2 ? [1, 2] : 1}
        gl={{ antialias: true, alpha: true, powerPreference: "high-performance" }}
        aria-label="Three-dimensional map of every chunk in the index. Drag or use the arrow keys to orbit, plus and minus to zoom."
      >
        {props.frame && <Frame color={ink} />}
        {props.neighbours && <Network positions={props.positions} styling={props.styling} dark={props.dark} signals={props.signals && quality > 0 ? (quality === 2 ? 260 : 120) : 0} />}
        <Cloud {...props} />
        {props.pillars && props.pillars.length > 0 && (
          <Skyline pillars={props.pillars} focus={props.focusPillar ?? null} ink={ink} onHover={props.onPillarHover} onPick={props.onPillarPick} />
        )}
        <Links links={props.links} anchor={props.anchor} positions={props.positions} dark={props.dark} />
        {props.anchor && <Beam anchor={props.anchor} dark={props.dark} />}
        {props.anchor && quality > 0 && <LinkPulses links={props.links} anchor={props.anchor} positions={props.positions} dark={props.dark} />}
        {props.anchor && <Marker position={props.anchor} color={ink} pulse />}
        {selectedAt && !props.reticle && <Marker position={selectedAt} color={ink} radius={0.05} />}
        {hoveredAt && <Marker position={hoveredAt} color={ink} radius={0.028} />}
        <Controls target={selectedAt ?? props.anchor} autoRotate={props.autoRotate} home={home} resetKey={props.resetKey ?? 0} nudgeRef={nudgeRef} />
        <LabelProjector labels={props.labels} layer={props.labelLayer} />
        <ReticleProjector at={props.reticle ? selectedAt : null} layerRef={reticleLayer} />
        <AdaptiveQuality quality={quality} onChange={setQuality} />
        {bloom && <Bloom />}
      </Canvas>
      <div ref={reticleLayer} className="pointer-events-none absolute left-0 top-0 z-[5] opacity-0" aria-hidden>
        {props.reticle && selectedAt && <Reticle key={props.selected} title={props.reticle.title} lines={props.reticle.lines} />}
      </div>
    </>
  );
}
