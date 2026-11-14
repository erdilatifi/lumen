import { useFrame, useThree } from "@react-three/fiber";
import { useEffect, useMemo, useRef } from "react";
import * as THREE from "three";
import { EffectComposer } from "three/examples/jsm/postprocessing/EffectComposer.js";
import { OutputPass } from "three/examples/jsm/postprocessing/OutputPass.js";
import { RenderPass } from "three/examples/jsm/postprocessing/RenderPass.js";
import { UnrealBloomPass } from "three/examples/jsm/postprocessing/UnrealBloomPass.js";
import type { Quality } from "./model";

export function Bloom() {
  const { gl, scene, camera, size, viewport } = useThree();
  const composer = useMemo(() => {
    const c = new EffectComposer(gl);
    c.addPass(new RenderPass(scene, camera));
    c.addPass(new UnrealBloomPass(new THREE.Vector2(256, 256), 0.75, 0.45, 0.55));
    c.addPass(new OutputPass());
    return c;
  }, [gl, scene, camera]);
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
const FAST_MS = 18.5;
const WINDOW_S = 1.5;
const WARMUP_S = 2.5;
const CLIMB_S = 6;
const RETRY_S = 24;

interface QualitySample {
  elapsed: number;
  frames: number;
  age: number;
  fastFor: number;
  cooldown: number;
}

function judge(s: QualitySample, quality: Quality, delta: number): Quality {
  s.elapsed += delta;
  s.age += delta;
  s.frames++;
  s.cooldown = Math.max(0, s.cooldown - delta);
  if (s.elapsed < WINDOW_S) return quality;
  const ms = (s.elapsed / s.frames) * 1000;
  s.elapsed = 0;
  s.frames = 0;
  if (s.age < WARMUP_S) return quality;
  if (ms > SLOW_MS && quality > 0) {
    s.fastFor = 0;
    s.cooldown = RETRY_S;
    return (quality - 1) as Quality;
  }
  if (ms < FAST_MS && quality < 2 && s.cooldown <= 0) {
    s.fastFor += WINDOW_S;
    if (s.fastFor >= CLIMB_S) {
      s.fastFor = 0;
      return (quality + 1) as Quality;
    }
    return quality;
  }
  if (ms >= FAST_MS) s.fastFor = 0;
  return quality;
}

export function AdaptiveQuality({ quality, onChange }: { quality: Quality; onChange: (q: Quality) => void }) {
  const sample = useRef<QualitySample>({ elapsed: 0, frames: 0, age: 0, fastFor: 0, cooldown: 0 });
  useFrame((_, delta) => {
    const next = judge(sample.current, quality, delta);
    if (next !== quality) onChange(next);
  });
  return null;
}
