import { useEffect, useMemo } from "react";
import * as THREE from "three";

export function useShaderMaterial(uniforms: Record<string, THREE.IUniform>, vertexShader: string, fragmentShader: string, dark: boolean) {
  const material = useMemo(
    () => new THREE.ShaderMaterial({ uniforms, vertexShader, fragmentShader, transparent: true, depthWrite: false, blending: dark ? THREE.AdditiveBlending : THREE.NormalBlending }),
    [uniforms, vertexShader, fragmentShader, dark],
  );
  useEffect(() => () => material.dispose(), [material]);
  return material;
}
