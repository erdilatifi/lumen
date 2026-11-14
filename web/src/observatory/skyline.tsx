import type { ThreeEvent } from "@react-three/fiber";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import * as THREE from "three";
import type { Pillar } from "./geometry";

export const FLOOR = -1.2;

const PILLAR_WIDTH = 0.055;
const pillarHeight = (p: Pillar) => 0.04 + p.missRate * 1.1;

export function Skyline({
  pillars,
  focus,
  ink,
  onHover,
  onPick,
}: {
  pillars: Pillar[];
  focus: number | null;
  ink: string;
  onHover?: (pillar: Pillar | null, x: number, y: number) => void;
  onPick?: (pillar: Pillar) => void;
}) {
  const mesh = useRef<THREE.InstancedMesh>(null);
  const [hovered, setHovered] = useState<number | null>(null);
  const edges = useMemo(() => {
    const pts: number[] = [];
    const h = PILLAR_WIDTH / 2;
    for (const p of pillars) {
      const [x, z] = p.base;
      const y0 = FLOOR;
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
      t.position.set(p.base[0], FLOOR + height / 2, p.base[1]);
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
