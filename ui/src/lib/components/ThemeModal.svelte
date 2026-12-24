<script lang="ts">
  import Modal from './Modal.svelte';
  import Icon from '../icons/Icon.svelte';
  import { displayThumb, type UIPhoto } from '../media';
  import { THEMES, chooseTheme, theme } from '../theme.svelte';

  let { photos, onClose }: { photos: UIPhoto[]; onClose: () => void } = $props();

  // The person's own latest photos, completed by drawn stand-ins.
  const samples = $derived(
    [11, 24, 37].map((seed, i) => displayThumb(photos[i] ?? { seed })),
  );

  // The orbit's day ticks, longer and coloured on days with photos.
  const TICKS = Array.from({ length: 17 }, (_, i) => {
    const angle = ((i - 8) * 3.1 * Math.PI) / 180;
    const day = [1, 5, 6, 8, 12].includes(i);
    const at = (r: number) => `${(90 + r * Math.sin(angle)).toFixed(1)} ${(206 - r * Math.cos(angle)).toFixed(1)}`;
    return { day, d: `M${at(196)}L${at(day ? 183 : 191)}` };
  });
</script>

<Modal title="Theme" sub="Your theme follows your account, here and on your other devices" icon="palette" wide {onClose}>
  <div class="pk-themes">
    <div class="pk-themes-grid" role="radiogroup" aria-label="Theme">
      {#each THEMES as t (t.id)}
        <label class="pk-theme" data-theme={t.id}>
          <input type="radio" name="theme" value={t.id} checked={theme.current.id === t.id} onclick={() => chooseTheme(t.id)} />
          <span class="pk-theme-head">
            {t.name}
            <span class="pk-theme-check"><Icon name="check" size={13} /></span>
          </span>
          <span class="pk-theme-photos" aria-hidden="true">
            {#each samples as src, i (i)}<img {src} alt="" />{/each}
          </span>
          <span class="pk-theme-row" aria-hidden="true">
            <span class="pk-theme-btn">Button</span>
            <span class="pk-theme-link">Link</span>
            <i style="background:var(--success)"></i><i style="background:var(--danger)"></i>
          </span>
          <svg class="pk-theme-orbit" viewBox="0 0 180 32" preserveAspectRatio="xMidYMin slice" aria-hidden="true">
            <circle cx="90" cy="206" r="204" />
            {#each TICKS as tick (tick.d)}<path d={tick.d} class={{ day: tick.day }} />{/each}
          </svg>
        </label>
      {/each}
    </div>
    <div class={['pk-theme-sync', { ok: theme.synced }]} role="status">
      <Icon name={theme.synced ? 'refresh-cw' : 'cloud-off'} size={15} />
      {theme.synced ? 'Synced' : 'Waiting for the server'}
    </div>
  </div>
</Modal>

<style>
  .pk-themes-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(180px, 1fr)); gap: 12px; }
  .pk-theme {
    position: relative; height: 150px; padding: 10px; overflow: hidden; cursor: pointer;
    display: flex; flex-direction: column; gap: 8px;
    background: var(--bg-base); color: var(--text);
    border: 2px solid var(--border); border-radius: 10px;
  }
  .pk-theme:hover { border-color: var(--border-strong); }
  .pk-theme:has(input:checked) { border-color: var(--accent); }
  .pk-theme:has(input:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
  .pk-theme input { position: absolute; opacity: 0; pointer-events: none; }
  .pk-theme-head { display: flex; align-items: center; justify-content: space-between; height: 20px; font-family: var(--font-display); font-weight: var(--fw-semibold); font-size: 14px; }
  .pk-theme-check { display: none; width: 20px; height: 20px; place-items: center; border-radius: var(--radius-pill); background: var(--accent); color: var(--accent-fg); }
  .pk-theme input:checked ~ .pk-theme-head .pk-theme-check { display: grid; }
  .pk-theme-photos { display: grid; grid-template-columns: repeat(3, 1fr); gap: 2px; height: 34px; flex: none; }
  .pk-theme-photos img { width: 100%; height: 34px; object-fit: cover; display: block; background: var(--photo-bg); }
  .pk-theme-row { display: flex; align-items: center; gap: 8px; font-size: var(--text-2xs); font-weight: var(--fw-medium); }
  .pk-theme-btn { padding: 2px 10px; border-radius: var(--radius-pill); background: var(--accent); color: var(--accent-fg); }
  .pk-theme-link { color: var(--accent-text); margin-right: auto; }
  .pk-theme-row i { width: 8px; height: 8px; border-radius: 50%; }
  .pk-theme-orbit { position: absolute; left: 0; right: 0; bottom: 0; width: 100%; height: 32px; }
  .pk-theme-orbit circle { fill: var(--surface); }
  .pk-theme-orbit path { stroke: var(--border-strong); stroke-width: 1; stroke-linecap: round; }
  .pk-theme-orbit path.day { stroke: var(--accent); stroke-width: 2.4; }
  .pk-theme-sync { display: flex; align-items: center; gap: 7px; margin-top: 14px; font-size: var(--text-xs); color: var(--text-muted); }
  .pk-theme-sync.ok { color: var(--success); }
</style>
