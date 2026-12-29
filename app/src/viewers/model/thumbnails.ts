import * as api from "../../lib/api";
import { TextureCanvas } from "../textureCanvas";

const WIDTH = 232;
const HEIGHT = 108;
/** The part of the game's pictures that the car fills. */
const CROP = { x: 0.09, y: 0.335, width: 0.8, height: 0.8 * (HEIGHT / WIDTH) };

/**
 * Draws the pictures of cars at `paths` one after the other and hands each one over as a URL.
 * Returns a function that stops it and frees the pictures.
 */
export function drawThumbnails(
  packageId: number,
  paths: string[],
  done: (path: string, url: string) => void,
): () => void {
  let stopped = false;
  const urls: string[] = [];
  const run = async () => {
    const source = document.createElement("canvas");
    const renderer = new TextureCanvas(source);
    const target = new OffscreenCanvas(WIDTH, HEIGHT);
    const context = target.getContext("2d")!;
    context.imageSmoothingQuality = "high";
    const draw = async (path: string) => {
      renderer.load(await api.texture(packageId, path, { maxSide: 512 }));
      renderer.draw({ channels: [true, true, true, true], exposure: 0 });
      const { width, height } = source;
      const { x, y, width: across, height: down } = CROP;
      context.drawImage(source, x * width, y * height, across * width, down * height, 0, 0, WIDTH, HEIGHT);
      return target.convertToBlob({ type: "image/webp", quality: 0.9 });
    };
    try {
      for (const path of paths) {
        // Without its picture a livery still has a name.
        const picture = await draw(path).catch(() => null);
        if (stopped) return;
        if (!picture) continue;
        const url = URL.createObjectURL(picture);
        urls.push(url);
        done(path, url);
      }
    } finally {
      renderer.dispose();
    }
  };
  // Without pictures the list still has names.
  run().catch(() => {});
  return () => {
    stopped = true;
    for (const url of urls) URL.revokeObjectURL(url);
  };
}
