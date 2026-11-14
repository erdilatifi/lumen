import { useFrame } from "@react-three/fiber";
import { useMemo, useRef, type RefObject } from "react";
import * as THREE from "three";
import { prefersReducedMotion } from "./palette";

type Vec3 = [number, number, number];

export function Marker({ track, color, pulse, radius = 0.04 }: { track: RefObject<THREE.Vector3 | null>; color: string; pulse?: boolean; radius?: number }) {
  const ring = useRef<THREE.Mesh>(null);
  useFrame(({ clock, camera }) => {
    const r = ring.current;
    if (!r) return;
    r.visible = !!track.current;
    if (track.current) r.position.copy(track.current);
    r.quaternion.copy(camera.quaternion);
    const s = pulse && !prefersReducedMotion() ? 1 + Math.sin(clock.elapsedTime * 3) * 0.18 : 1;
    r.scale.setScalar(s);
  });
  return (
    <mesh ref={ring} raycast={() => null}>
      <ringGeometry args={[radius * 0.8, radius, 48]} />
      <meshBasicMaterial color={color} transparent opacity={0.9} depthWrite={false} side={THREE.DoubleSide} />
    </mesh>
  );
}

export function ReticleProjector({ track, layerRef }: { track: RefObject<THREE.Vector3 | null>; layerRef: RefObject<HTMLDivElement | null> }) {
  const v = useMemo(() => new THREE.Vector3(), []);
  useFrame(({ camera, size }) => {
    const node = layerRef.current;
    if (!node) return;
    if (!track.current) {
      node.style.opacity = "0";
      return;
    }
    v.copy(track.current).project(camera);
    const visible = v.z < 1 && Math.abs(v.x) < 1.1 && Math.abs(v.y) < 1.1;
    node.style.opacity = visible ? "1" : "0";
    node.style.transform = `translate(${((v.x + 1) / 2) * size.width}px, ${((1 - v.y) / 2) * size.height}px)`;
  });
  return null;
}

const ARCS = [0, 90, 180, 270];

export function Reticle({ title, lines }: { title: string; lines: string[] }) {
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

export function LabelProjector({ labels, layer }: { labels: { position: Vec3; text: string }[]; layer: RefObject<HTMLDivElement | null> }) {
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
