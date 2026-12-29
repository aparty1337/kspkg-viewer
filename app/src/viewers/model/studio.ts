import {
  BackSide,
  BoxGeometry,
  Color,
  Mesh,
  MeshBasicMaterial,
  PlaneGeometry,
  PMREMGenerator,
  Scene,
  ShaderMaterial,
  type Texture,
  Vector2,
  type WebGLRenderer,
  type WebGLRenderTarget,
} from "three";

/** Width, height, position and brightness of the lamps in the studio. They face the middle. */
const LAMPS: [width: number, height: number, x: number, y: number, z: number, light: number][] = [
  // Overhead: a soft box whose edges draw the highlights along the roof, the bonnet and the shoulders.
  [4.5, 11, 0, 8, 0, 9],
  // Strips along the sides, one brighter than the other.
  [15, 1.6, 11, 3.2, 1, 11],
  [15, 1.2, -11, 3, -1, 8],
  [7, 1.6, 0, 4.5, 14, 7],
  [9, 1.4, 0, 4, -14, 8],
];

/** Light for reflections and shading: a dark room with soft boxes. */
export function createEnvironment(renderer: WebGLRenderer): WebGLRenderTarget {
  const room = new Scene();
  const box = new BoxGeometry(40, 20, 40);
  const walls = [0.12, 0.12, 0.22, 0.03, 0.12, 0.12].map(
    (light) => new MeshBasicMaterial({ color: new Color(light, light, light * 1.04), side: BackSide }),
  );
  const shell = new Mesh(box, walls);
  shell.position.y = 6;
  room.add(shell);
  const plane = new PlaneGeometry();
  const lamps = LAMPS.map(([width, height, x, y, z, light]) => {
    const lamp = new Mesh(plane, new MeshBasicMaterial({ color: new Color(light, light, light) }));
    lamp.position.set(x, y, z);
    lamp.scale.set(width, height, 1);
    if (x === 0 && z === 0) lamp.rotation.set(Math.PI / 2, 0, 0);
    else lamp.lookAt(0, 0.5, 0);
    room.add(lamp);
    return lamp;
  });
  const generator = new PMREMGenerator(renderer);
  const target = generator.fromScene(room, 0.02, 0.1, 100, { size: 512 });
  generator.dispose();
  for (const lamp of lamps) lamp.material.dispose();
  for (const wall of walls) wall.dispose();
  plane.dispose();
  box.dispose();
  return target;
}

/** A pool of light on the ground that fades into the black background, with the shadow of the model. */
export class Floor extends Mesh<PlaneGeometry, ShaderMaterial> {
  constructor() {
    const material = new ShaderMaterial({
      uniforms: {
        shadow: { value: null },
        hasShadow: { value: false },
        shadowCenter: { value: new Vector2() },
        shadowSize: { value: new Vector2(1, 1) },
        radius: { value: 1 },
      },
      vertexShader: `
        varying vec2 ground;
        void main() {
          vec4 world = modelMatrix * vec4(position, 1.0);
          ground = world.xz;
          gl_Position = projectionMatrix * viewMatrix * world;
        }`,
      fragmentShader: `
        uniform sampler2D shadow;
        uniform bool hasShadow;
        uniform vec2 shadowCenter;
        uniform vec2 shadowSize;
        uniform float radius;
        varying vec2 ground;
        void main() {
          vec2 at = (ground - shadowCenter) / shadowSize;
          float inside = step(max(abs(at.x), abs(at.y)), 0.5);
          float dark = hasShadow ? texture2D(shadow, vec2(0.5 - at.x, 0.5 - at.y)).r * inside
                                 : 0.9 * smoothstep(0.62, 0.3, length(at));
          float light = smoothstep(1.0, 0.0, length(ground - shadowCenter) / radius);
          // Dither, because the gradient spans only a few of the 256 levels.
          float noise = fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(0.06711056, 0.00583715))));
          vec3 color = vec3(0.155, 0.157, 0.165) * light * light * (1.0 - dark);
          gl_FragColor = vec4(color + (noise - 0.5) / 255.0, 1.0);
        }`,
      depthWrite: false,
    });
    super(new PlaneGeometry(2, 2).rotateX(-Math.PI / 2), material);
    this.renderOrder = -1000;
    this.frustumCulled = false;
  }

  /** `size` is the size of the shadow, across X and Z. */
  place(height: number, center: Vector2, size: Vector2, radius: number) {
    const { uniforms } = this.material;
    this.position.set(center.x, height, center.y);
    this.scale.setScalar(radius);
    uniforms["shadowCenter"]!.value.copy(center);
    uniforms["shadowSize"]!.value.copy(size);
    uniforms["radius"]!.value = radius;
  }

  set shadow(texture: Texture | null) {
    this.material.uniforms["shadow"]!.value = texture;
    this.material.uniforms["hasShadow"]!.value = texture !== null;
  }

  dispose() {
    this.geometry.dispose();
    this.material.dispose();
  }
}
