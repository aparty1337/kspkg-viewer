<script lang="ts" module>
  export interface MenuItem {
    label: string;
    run: () => void;
    danger?: boolean;
  }

  /** A right click, or just the place for a menu opened by keyboard. */
  export type MenuEvent = Pick<MouseEvent, "clientX" | "clientY"> & Partial<Pick<MouseEvent, "preventDefault">>;

  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

  export function showMenu(event: MenuEvent, items: MenuItem[]) {
    event.preventDefault?.();
    menu = { x: event.clientX, y: event.clientY, items };
  }
</script>

<script lang="ts">
  let width = $state(0);
  let height = $state(0);

  function choose(item: MenuItem) {
    menu = null;
    item.run();
  }
</script>

<svelte:window
  onpointerdown={() => (menu = null)}
  onblur={() => (menu = null)}
  onkeydown={(event) => event.key === "Escape" && (menu = null)}
/>

{#if menu}
  <div
    class="menu"
    role="menu"
    tabindex="-1"
    bind:offsetWidth={width}
    bind:offsetHeight={height}
    style:left="{Math.min(menu.x, window.innerWidth - width - 8)}px"
    style:top="{Math.min(menu.y, window.innerHeight - height - 8)}px"
    onpointerdown={(event) => event.stopPropagation()}
  >
    {#each menu.items as item (item.label)}
      <button class={{ danger: item.danger }} role="menuitem" onclick={() => choose(item)}>{item.label}</button>
    {/each}
  </div>
{/if}

<style>
  .menu {
    position: fixed;
    z-index: 50;
    display: grid;
    min-width: 180px;
    padding: 4px;
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    background: #101010;
    box-shadow: 0 12px 32px #000c;
  }

  button {
    padding: 6px 10px;
    border-radius: 6px;
    text-align: left;
    white-space: nowrap;
  }

  button:hover {
    background: var(--active);
  }

  .danger {
    color: var(--red);
  }
</style>
