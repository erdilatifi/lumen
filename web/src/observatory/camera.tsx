import { useFrame, useThree } from "@react-three/fiber";
import { useEffect, useMemo, useRef, type RefObject } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { still, type Nudge } from "./nudge";
import { prefersReducedMotion } from "./palette";

type Vec3 = [number, number, number];

export function Controls({
  target,
  autoRotate,
  home,
  resetKey,
  nudgeRef,
  approach = null,
  approachKey = "",
}: {
  target: RefObject<THREE.Vector3 | null>;
  autoRotate: boolean;
  home: Vec3;
  resetKey: number;
  nudgeRef: RefObject<Nudge>;
  approach?: number | null;
  approachKey?: string;
}) {
  const controls = useRef<OrbitControls | null>(null);
  const homing = useRef(true);
  const approaching = useRef(false);
  const lastApproach = useRef("");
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
    const stopHoming = () => {
      homing.current = false;
      approaching.current = false;
    };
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
    if (approachKey !== lastApproach.current) {
      lastApproach.current = approachKey;
      approaching.current = approach !== null;
      if (approach === null) homing.current = true;
    }
    const n = nudgeRef.current;
    if (n.interrupted) homing.current = approaching.current = false;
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
    if (approaching.current && approach !== null && !homing.current) {
      const offset = state.camera.position.clone().sub(c.target);
      const length = offset.length();
      const next = prefersReducedMotion() ? approach : length + (approach - length) * 0.035;
      state.camera.position.copy(c.target).add(offset.setLength(next));
      if (Math.abs(next - approach) < 0.01) approaching.current = false;
    }
    c.autoRotate = autoRotate && !homing.current && !prefersReducedMotion();
    if (target.current) goal.copy(target.current);
    else goal.set(0, 0, 0);
    c.target.lerp(goal, 0.06);
    c.update();
  });
  return null;
}
