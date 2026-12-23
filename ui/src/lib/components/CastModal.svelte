<script lang="ts">
  import Modal from './Modal.svelte';
  import Icon from '../icons/Icon.svelte';
  import { api, type CastDevice } from '../api';
  import { cast, googleCastSupport, isApple, startCast, type CastSource, type CastTarget } from '../cast.svelte';

  let { source, onClose }: { source: CastSource; onClose: () => void } = $props();

  let devices = $state<CastDevice[] | null>(null); // null while searching
  let connecting = $state(false);

  async function search() {
    devices = null;
    devices = await api.castDevices().catch(() => []);
  }
  $effect(() => void search());

  async function pick(target: CastTarget) {
    connecting = true;
    const ok = await startCast(source, target);
    connecting = false;
    if (ok) onClose();
  }

  function slideshow() {
    cast.slideshow = source;
    onClose();
  }

  // Runs before the lightbox's own Escape handler, which would close it as well.
  $effect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.stopImmediatePropagation();
      onClose();
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  });
</script>

<Modal title="Show on a TV" sub={source.title} icon="cast" {onClose}>
  <div class="pk-list">
    {#if googleCastSupport !== 'no'}
      <button class="pk-listrow pk-cast-row" disabled={connecting || googleCastSupport !== 'ok'} onclick={() => pick({ kind: 'google' })}>
        <span class="pk-listrow-ic"><Icon name="cast" size={15} /></span>
        <span class="pk-listrow-main">
          <span class="pk-listrow-name">Chromecast</span>
          <span class="pk-listrow-sub">
            {googleCastSupport === 'ok' ? 'Chromecast and Google TV. Loads Google’s Cast library.' : 'Only available when Photon is opened over HTTPS.'}
          </span>
        </span>
      </button>
    {/if}

    {#each devices ?? [] as d (d.id)}
      <button class="pk-listrow pk-cast-row" disabled={connecting} onclick={() => pick({ kind: 'dlna', id: d.id, name: d.name })}>
        <span class="pk-listrow-ic"><Icon name="tv" size={15} /></span>
        <span class="pk-listrow-main">
          <span class="pk-listrow-name">{d.name}</span>
          <span class="pk-listrow-sub">TV on the server’s network (DLNA)</span>
        </span>
      </button>
    {/each}

    <button class="pk-listrow pk-cast-row" disabled={connecting} onclick={slideshow}>
      <span class="pk-listrow-ic"><Icon name="maximize" size={15} /></span>
      <span class="pk-listrow-main">
        <span class="pk-listrow-name">{isApple ? 'Apple TV, by screen mirroring' : 'Full screen on this device'}</span>
        <span class="pk-listrow-sub">
          {isApple
            ? 'Safari cannot send photos over AirPlay. Turn on Screen Mirroring in Control Center, then open this full-screen view.'
            : 'For a connected display or a mirrored screen.'}
        </span>
      </span>
    </button>
  </div>

  <div class="pk-cast-search" role="status">
    {#if devices === null}
      <Icon name="loader-circle" size={14} spin />Looking for TVs…
    {:else}
      {devices.length ? '' : 'The server found no DLNA TV on its network.'}
      <button class="pk-meta-link" disabled={connecting} onclick={search}><Icon name="refresh-cw" size={14} />Search again</button>
    {/if}
  </div>
</Modal>

<style>
  /* The dialog is wider than a phone, and phones do cast. */
  :global(.pk-modal:has(.pk-cast-row)) { max-width: calc(100vw - 48px); }
  .pk-cast-row { width: 100%; text-align: left; cursor: pointer; }
  .pk-cast-row:hover:not(:disabled) { background: var(--accent-soft); border-color: var(--accent-soft-bd); }
  .pk-cast-row:disabled { opacity: 0.55; cursor: default; }
  .pk-cast-row .pk-listrow-name, .pk-cast-row .pk-listrow-sub { display: block; white-space: normal; }
  .pk-cast-search { display: flex; align-items: center; gap: 8px; margin-top: 14px; font-size: var(--text-xs); color: var(--text-faint); }
</style>
