import { useFrame, useThree } from "@react-three/fiber";
import { useEffect, useMemo, useRef } from "react";
import * as THREE from "three";
import { EffectComposer } from "three/examples/jsm/postprocessing/EffectComposer.js";
import { OutputPass } from "three/examples/jsm/postprocessing/OutputPass.js";
import { RenderPass } from "three/examples/jsm/postprocessing/RenderPass.js";
import { UnrealBloomPass } from "three/examples/jsm/postprocessing/UnrealBloomPass.js";
import type { Quality } from "./model";

export function Bloom({ samples }: { samples: number }) {
  const { gl, scene, camera, size, viewport } = useThree();
  const composer = useMemo(() => {
    const c = new EffectComposer(gl, new THREE.WebGLRenderTarget(1, 1, { type: THREE.HalfFloatType, samples }));
    c.addPass(new RenderPass(scene, camera));
    c.addPass(new UnrealBloomPass(new THREE.Vector2(256, 256), 0.35, 0.3, 0.7));
    c.addPass(new OutputPass());
    return c;
  }, [gl, scene, camera, samples]);
  useEffect(() => {
    gl.setClearColor(0x000000, 1);
    return () => {
      gl.setClearColor(0x000000, 0);
      composer.dispose();
    };
  }, [gl, composer]);
  useEffect(() => {
    composer.setPixelRatio(viewport.dpr);
    composer.setSize(size.width, size.height);
  }, [composer, size, viewport.dpr]);
  useFrame(() => composer.render(), 1);
  return null;
}

const SLOW_MS = 26;
const FAST_MS = 19;
const WINDOW_S = 1.5;
const STALLED_S = 0.25;

export function AdaptiveQuality({ quality, onChange }: { quality: Quality; onChange: (q: Quality) => void }) {
  const sample = useRef({ elapsed: 0, frames: 0, fastFor: 0 });
  useFrame((_, delta) => {
    if (delta > STALLED_S) return;
    const s = sample.current;
    s.elapsed += delta;
    s.frames++;
    if (s.elapsed < WINDOW_S) return;
    const ms = (s.elapsed / s.frames) * 1000;
    s.elapsed = 0;
    s.frames = 0;
    if (ms > SLOW_MS && quality > 0) {
      s.fastFor = 0;
      onChange((quality - 1) as Quality);
    } else if (ms < FAST_MS && quality < 2) {
      s.fastFor += WINDOW_S;
      if (s.fastFor >= WINDOW_S * 4) {
        s.fastFor = 0;
        onChange((quality + 1) as Quality);
      }
    } else s.fastFor = 0;
  });
  return null;
}
