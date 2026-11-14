import { useFrame, useThree } from "@react-three/fiber";
import { useEffect, useMemo, useRef } from "react";
import * as THREE from "three";

interface Pointer {
  x: number;
  y: number;
  inside: boolean;
  dirty: boolean;
  select: boolean;
}

const CLICK_SLOP_PX = 5;

export function usePointPicking(
  geometry: THREE.BufferGeometry,
  material: THREE.ShaderMaterial,
  onHover: (index: number | null, x: number, y: number) => void,
  onSelect: (index: number | null) => void,
) {
  const { gl } = useThree();
  const pointer = useRef<Pointer>({ x: 0, y: 0, inside: false, dirty: false, select: false });
  const pressed = useRef<{ x: number; y: number } | null>(null);
  const pixel = useRef(new Uint8Array(4));
  const clear = useRef(new THREE.Color());
  const handlers = useRef({ onHover, onSelect });
  useEffect(() => {
    handlers.current = { onHover, onSelect };
  });

  const pick = useMemo(() => {
    const count = geometry.getAttribute("position").count;
    geometry.setAttribute("pickId", new THREE.BufferAttribute(Float32Array.from({ length: count }, (_, i) => i), 1));
    const points = new THREE.Points(geometry, material);
    points.frustumCulled = false;
    const scene = new THREE.Scene().add(points);
    return { scene, target: new THREE.WebGLRenderTarget(1, 1) };
  }, [geometry, material]);
  useEffect(() => () => pick.target.dispose(), [pick]);

  useEffect(() => {
    const el = gl.domElement;
    const move = (e: PointerEvent) => (pointer.current = { ...pointer.current, x: e.offsetX, y: e.offsetY, inside: true, dirty: true });
    const leave = () => (pointer.current = { ...pointer.current, inside: false, dirty: true });
    const down = (e: PointerEvent) => (pressed.current = { x: e.clientX, y: e.clientY });
    const up = (e: PointerEvent) => {
      const from = pressed.current;
      pressed.current = null;
      if (!from || Math.hypot(e.clientX - from.x, e.clientY - from.y) > CLICK_SLOP_PX) return;
      pointer.current = { x: e.offsetX, y: e.offsetY, inside: true, dirty: true, select: true };
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerleave", leave);
    el.addEventListener("pointerdown", down);
    el.addEventListener("pointerup", up);
    return () => {
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerleave", leave);
      el.removeEventListener("pointerdown", down);
      el.removeEventListener("pointerup", up);
    };
  }, [gl]);

  useFrame(({ gl: renderer, camera, size }) => {
    const p = pointer.current;
    if (!p.dirty) return;
    pointer.current = { ...p, dirty: false, select: false };
    let index: number | null = null;
    if (p.inside) {
      const dpr = renderer.getPixelRatio();
      const view = camera as THREE.PerspectiveCamera;
      const alpha = renderer.getClearAlpha();
      renderer.getClearColor(clear.current);
      view.setViewOffset(size.width * dpr, size.height * dpr, Math.floor(p.x * dpr), Math.floor(p.y * dpr), 1, 1);
      renderer.setRenderTarget(pick.target);
      renderer.setClearColor(0x000000, 0);
      renderer.clear();
      renderer.render(pick.scene, view);
      renderer.setRenderTarget(null);
      renderer.setClearColor(clear.current, alpha);
      view.clearViewOffset();
      renderer.readRenderTargetPixels(pick.target, 0, 0, 1, 1, pixel.current);
      const [r = 0, g = 0, b = 0] = pixel.current;
      const id = r + g * 256 + b * 65536;
      index = id > 0 ? id - 1 : null;
    }
    handlers.current.onHover(index, p.x, p.y);
    if (p.select) handlers.current.onSelect(index);
  });
}
