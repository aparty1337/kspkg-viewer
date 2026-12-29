<script lang="ts">
  import Box from "@lucide/svelte/icons/box";
  import Braces from "@lucide/svelte/icons/braces";
  import Car from "@lucide/svelte/icons/car";
  import FileIcon from "@lucide/svelte/icons/file";
  import FileText from "@lucide/svelte/icons/file-text";
  import ImageIcon from "@lucide/svelte/icons/image";
  import Languages from "@lucide/svelte/icons/languages";
  import Palette from "@lucide/svelte/icons/palette";
  import Route from "@lucide/svelte/icons/route";
  import Spline from "@lucide/svelte/icons/spline";
  import Type from "@lucide/svelte/icons/type";
  import Volume2 from "@lucide/svelte/icons/volume-2";

  import { extension } from "./files";

  let { path, size = 15 }: { path: string; size?: number } = $props();

  const ICONS = new Map(
    Object.entries({
    mesh: Box,
    actor: Car,
    car: Car,
    visualcarpreset: Car,
    carfinalstate: Car,
    texture: ImageIcon,
    texturemips: ImageIcon,
    png: ImageIcon,
    jpg: ImageIcon,
    svg: ImageIcon,
    dds: ImageIcon,
    material: Palette,
    oemmultilayercolor: Palette,
    bank: Volume2,
    ttf: Type,
    otf: Type,
    loc: Languages,
    js: Braces,
    ts: Braces,
    css: Braces,
    less: Braces,
    html: Braces,
    json: Braces,
    curve: Spline,
    curve4: Spline,
    aisplinedata: Route,
    track: Route,
    scene: Route,
    txt: FileText,
    md: FileText,
    ini: FileText,
    csv: FileText,
    }),
  );
  const Icon = $derived(ICONS.get(extension(path)) ?? FileIcon);
</script>

<Icon {size} strokeWidth={1.7} />
