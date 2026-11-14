import { Canvas, useFrame, useThree, type ThreeEvent } from "@react-three/fiber";
import { useEffect, useMemo, useRef, type RefObject } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { Link, Styling } from "./model";
import { prefersReducedMotion } from "./palette";

const vertexShader = `
attribute float size;
attribute float alpha;
attribute vec3 tint;
uniform float uScale;
varying vec3 vTint;
varying float vAlpha;
void main() {
  vTint = tint;
  vAlpha = alpha;
  vec4 mv = modelViewMatrix * vec4(position, 1.0);
  gl_PointSize = clamp(size * uScale / -mv.z, 1.5, 64.0);
  gl_Position = projectionMatrix * mv;
}`;

const fragmentShader = `
uniform float uGlow;
varying vec3 vTint;
varying float vAlpha;
void main() {
  vec2 c = gl_PointCoord - 0.5;
  float d = length(c);
  if (d > 0.5) discard;
  float core = smoothstep(0.24, 0.08, d);
  float halo = exp(-d * d * 22.0) * uGlow;
  float a = clamp(core + halo, 0.0, 1.0) * vAlpha;
  gl_FragColor = vec4(vTint * (0.85 + core * 0.35), a);
}`;

export interface SceneProps {
  positions: Float32Array;
  morphTarget?: Float32Array | null;
  morph?: RefObject<number>;
  styling: Styling;
  links: Link[];
  anchor: [number, number, number] | null;
  selected: number | null;
  dark: boolean;
  labels: { position: [number, number, number]; text: string }[];
  labelLayer: RefObject<HTMLDivElement | null>;
  autoRotate: boolean;
  onHover: (index: number | null, x: number, y: number) => void;
  onSelect: (index: number | null) => void;
}

function Cloud({ positions, morphTarget, morph, styling, dark, onHover, onSelect }: SceneProps) {
  const material = useRef<THREE.ShaderMaterial>(null);
  const { size, gl } = useThree();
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

  useFrame((_, delta) => {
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

  const uniforms = useMemo(() => ({ uScale: { value: 10 }, uGlow: { value: dark ? 0.55 : 0.18 } }), [dark]);

  return (
    <points
      geometry={geometry}
      onPointerMove={(e: ThreeEvent<PointerEvent>) => {
        const i = nearestVisible(e, styling);
        onHover(i, e.nativeEvent.offsetX, e.nativeEvent.offsetY);
      }}
      onPointerOut={() => onHover(null, 0, 0)}
      onClick={(e: ThreeEvent<MouseEvent>) => {
        e.stopPropagation();
        onSelect(nearestVisible(e, styling));
      }}
    >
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

function nearestVisible(e: ThreeEvent<PointerEvent | MouseEvent>, styling: Styling): number | null {
  const candidates = e.intersections.filter((x) => x.index !== undefined && (styling.alphas[x.index] ?? 0) > 0.2);
  const best = candidates.sort((a, b) => (a.distanceToRay ?? 0) - (b.distanceToRay ?? 0))[0];
  return best?.index ?? null;
}

function Links({ links, anchor, positions }: { links: Link[]; anchor: [number, number, number] | null; positions: Float32Array }) {
  const geometry = useMemo(() => {
    const g = new THREE.BufferGeometry();
    if (!anchor) return g;
    const pos = new Float32Array(links.length * 6);
    const col = new Float32Array(links.length * 6);
    links.forEach((l, i) => {
      pos.set(anchor, i * 6);
      pos.set([positions[l.to * 3]!, positions[l.to * 3 + 1]!, positions[l.to * 3 + 2]!], i * 6 + 3);
      const faint = l.color.map((c) => c * 0.15);
      col.set(faint, i * 6);
      col.set(l.color.map((c) => c * l.strength), i * 6 + 3);
    });
    g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
    g.setAttribute("color", new THREE.BufferAttribute(col, 3));
    return g;
  }, [links, anchor, positions]);
  useEffect(() => () => geometry.dispose(), [geometry]);
  return (
    <lineSegments geometry={geometry} raycast={() => null}>
      <lineBasicMaterial vertexColors transparent opacity={0.7} blending={THREE.AdditiveBlending} depthWrite={false} />
    </lineSegments>
  );
}

function Marker({ position, color, pulse }: { position: [number, number, number]; color: string; pulse?: boolean }) {
  const ring = useRef<THREE.Mesh>(null);
  const { camera } = useThree();
  useFrame(({ clock }) => {
    const r = ring.current;
    if (!r) return;
    r.quaternion.copy(camera.quaternion);
    const s = pulse && !prefersReducedMotion() ? 1 + Math.sin(clock.elapsedTime * 3) * 0.18 : 1;
    r.scale.setScalar(s);
  });
  return (
    <mesh ref={ring} position={position} raycast={() => null}>
      <ringGeometry args={[0.035, 0.045, 48]} />
      <meshBasicMaterial color={color} transparent opacity={0.9} depthWrite={false} side={THREE.DoubleSide} />
    </mesh>
  );
}

function Controls({ target, autoRotate }: { target: [number, number, number] | null; autoRotate: boolean }) {
  const { camera, gl } = useThree();
  const controls = useRef<OrbitControls | null>(null);
  useEffect(() => {
    const c = new OrbitControls(camera, gl.domElement);
    c.enableDamping = true;
    c.dampingFactor = 0.08;
    c.minDistance = 0.4;
    c.maxDistance = 8;
    c.rotateSpeed = 0.6;
    c.autoRotateSpeed = 0.35;
    controls.current = c;
    return () => {
      c.dispose();
      controls.current = null;
    };
  }, [camera, gl]);
  const goal = useMemo(() => new THREE.Vector3(), []);
  useFrame(() => {
    const c = controls.current;
    if (!c) return;
    c.autoRotate = autoRotate && !prefersReducedMotion();
    goal.set(...(target ?? [0, 0, 0]));
    c.target.lerp(goal, 0.06);
    c.update();
  });
  return null;
}

function LabelProjector({ labels, layer }: { labels: SceneProps["labels"]; layer: RefObject<HTMLDivElement | null> }) {
  const { camera, size } = useThree();
  const v = useMemo(() => new THREE.Vector3(), []);
  useFrame(() => {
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
  const selectedAt =
    props.selected !== null
      ? ([props.positions[props.selected * 3]!, props.positions[props.selected * 3 + 1]!, props.positions[props.selected * 3 + 2]!] as [number, number, number])
      : null;
  return (
    <Canvas
      camera={{ position: [0, 0.35, 2.7], fov: 50, near: 0.01, far: 50 }}
      dpr={[1, 2]}
      gl={{ antialias: true, alpha: true, powerPreference: "high-performance" }}
      raycaster={{ params: { Mesh: {}, Line: { threshold: 1 }, LOD: {}, Points: { threshold: 0.03 }, Sprite: {} } }}
      onPointerMissed={() => props.onSelect(null)}
      aria-label="Three-dimensional map of every chunk in the index"
    >
      <Cloud {...props} />
      <Links links={props.links} anchor={props.anchor} positions={props.positions} />
      {props.anchor && <Marker position={props.anchor} color={props.dark ? "#f2f6fb" : "#0d1117"} pulse />}
      {selectedAt && <Marker position={selectedAt} color={props.dark ? "#5ad8ff" : "#0b7fa6"} />}
      <Controls target={selectedAt ?? props.anchor} autoRotate={props.autoRotate} />
      <LabelProjector labels={props.labels} layer={props.labelLayer} />
    </Canvas>
  );
}
