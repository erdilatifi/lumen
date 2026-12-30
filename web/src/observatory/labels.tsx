import { useFrame } from "@react-three/fiber";
import { useEffect, useMemo, useRef, type ReactNode, type RefObject } from "react";
import * as THREE from "three";
import type { Vec3 } from "./geometry";
import { cn } from "@/lib/utils";

export interface Tag {
  key: string;
  label: string;
  centre: Vec3;
  orbit: number;
  strong: boolean;
}

const GAP = 6;
const LINE = 16;

const allocate = (n: number) => ({
  widths: new Float32Array(n),
  boxes: new Float32Array(n * 3),
  x: new Float32Array(n).fill(Number.NaN),
  y: new Float32Array(n).fill(Number.NaN),
  shown: new Uint8Array(n),
});

export function TagProjector({ tags, layerRef, live }: { tags: Tag[]; layerRef: RefObject<HTMLDivElement | null>; live: RefObject<number> }) {
  const at = useMemo(() => new THREE.Vector3(), []);
  const up = useMemo(() => new THREE.Vector3(), []);
  const slots = useRef(allocate(0));
  useEffect(() => {
    slots.current = allocate(tags.length);
  }, [tags]);
  useFrame(({ camera, size }) => {
    const layer = layerRef.current;
    const memory = slots.current;
    if (!layer || memory.shown.length !== tags.length) return;
    const settled = live.current >= 1;
    let placed = 0;
    for (let i = 0; i < tags.length; i++) {
      const node = layer.children[i] as HTMLElement | undefined;
      const tag = tags[i]!;
      if (!node) continue;
      if (!memory.widths[i]) memory.widths[i] = node.offsetWidth;
      at.set(tag.centre[0], tag.centre[1], tag.centre[2]);
      if (tag.orbit) at.add(up.setFromMatrixColumn(camera.matrixWorld, 1).multiplyScalar(tag.orbit));
      at.project(camera);
      const x = Math.round(((at.x + 1) / 2) * size.width);
      const y = Math.round(((1 - at.y) / 2) * size.height);
      const w = memory.widths[i]!;
      let show = settled && at.z < 1 && Math.abs(at.x) < 1.02 && Math.abs(at.y) < 1.02;
      for (let b = 0; show && b < placed; b++) {
        const bx = memory.boxes[b * 3]!;
        const by = memory.boxes[b * 3 + 1]!;
        const bw = memory.boxes[b * 3 + 2]!;
        if (Math.abs(x - bx) < (w + bw) / 2 + GAP && Math.abs(y - by) < LINE) show = false;
      }
      if (show) {
        memory.boxes.set([x, y, w], placed * 3);
        placed++;
      }
      if (Number(show) !== memory.shown[i]) {
        memory.shown[i] = Number(show);
        node.style.opacity = show ? "1" : "0";
      }
      if (show && (x !== memory.x[i] || y !== memory.y[i])) {
        memory.x[i] = x;
        memory.y[i] = y;
        node.style.transform = `translate(${x}px, ${y}px) translate(-50%, -100%)`;
      }
    }
  });
  return null;
}

export function TagLayer({ tags, layerRef }: { tags: Tag[]; layerRef: RefObject<HTMLDivElement | null> }) {
  return (
    <div ref={layerRef} className="pointer-events-none absolute inset-0 z-[3] overflow-hidden" aria-hidden>
      {tags.map((t) => (
        <span
          key={t.key}
          className={cn(
            "absolute left-0 top-0 max-w-48 truncate whitespace-nowrap px-1 font-mono text-[0.625rem] uppercase tracking-[0.12em] opacity-0 transition-opacity duration-300",
            t.strong ? "bg-fg text-bg" : "bg-bg/70 text-muted",
          )}
        >
          {t.label}
        </span>
      ))}
    </div>
  );
}

export function Settled({ live, children }: { live: RefObject<number>; children: ReactNode }) {
  const group = useRef<THREE.Group>(null);
  useFrame(() => {
    if (group.current) group.current.visible = live.current >= 1;
  });
  return <group ref={group}>{children}</group>;
}

const CIRCLE = (() => {
  const points = new Float32Array(128 * 3);
  for (let i = 0; i < 128; i++) {
    points[i * 3] = Math.cos((i / 128) * Math.PI * 2);
    points[i * 3 + 1] = Math.sin((i / 128) * Math.PI * 2);
  }
  return new THREE.BufferGeometry().setAttribute("position", new THREE.BufferAttribute(points, 3));
})();

export function Rings({ radii, ink }: { radii: number[]; ink: string }) {
  const group = useRef<THREE.Group>(null);
  useFrame(({ camera }) => {
    group.current?.quaternion.copy(camera.quaternion);
  });
  return (
    <group ref={group}>
      {radii.map((r, i) => (
        <lineLoop key={r} geometry={CIRCLE} scale={r} raycast={() => null}>
          <lineBasicMaterial color={ink} transparent opacity={0.34 - i * 0.05} depthWrite={false} />
        </lineLoop>
      ))}
    </group>
  );
}
