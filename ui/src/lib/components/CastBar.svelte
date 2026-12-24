<script lang="ts">
  /* Remote control of the ongoing cast; stays visible while browsing. */
  import Icon from '../icons/Icon.svelte';
  import { cast, castStep, castTogglePlay, stopCast } from '../cast.svelte';
</script>

{#if cast.current}
  {@const c = cast.current}
  <div class="pk-castbar" role="region" aria-label="Casting">
    <Icon name="cast" size={17} color="var(--accent-text)" />
    <div class="pk-castbar-text">
      <div class="pk-castbar-title">{c.title}</div>
      <div class="pk-castbar-sub">{c.screen}{c.items.length > 1 ? ` · ${c.index + 1} / ${c.items.length}` : ''}</div>
    </div>
    {#if c.items.length > 1}
      <button class="pk-iconbtn" onclick={() => castStep(-1)} aria-label="Previous photo"><Icon name="skip-back" size={16} /></button>
      <button class="pk-iconbtn" onclick={castTogglePlay} aria-label={c.playing ? 'Pause' : 'Play'}><Icon name={c.playing ? 'pause' : 'play'} size={16} /></button>
      <button class="pk-iconbtn" onclick={() => castStep(1)} aria-label="Next photo"><Icon name="skip-forward" size={16} /></button>
    {/if}
    <button class="pk-iconbtn" onclick={stopCast} aria-label="Stop casting"><Icon name="x" size={17} /></button>
  </div>
{/if}

<style>
  /* Above the lightbox (50), clear of its filmstrip; below modals (70). */
  .pk-castbar {
    position: fixed; left: 50%; bottom: 104px; transform: translateX(-50%); z-index: 65;
    display: flex; align-items: center; gap: 6px; max-width: calc(100vw - 32px);
    padding: 8px 10px 8px 14px; color: var(--text); background: var(--surface);
    border: 1px solid var(--border); border-radius: var(--radius-xl); box-shadow: var(--shadow-xl);
  }
  .pk-castbar-text { min-width: 0; margin: 0 8px 0 6px; }
  .pk-castbar-title { font-size: var(--text-sm); font-weight: var(--fw-medium); max-width: 220px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pk-castbar-sub { font-size: var(--text-2xs); color: var(--text-faint); white-space: nowrap; }
  .pk-castbar :global(svg) { flex: none; }
</style>
