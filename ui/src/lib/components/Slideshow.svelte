<script lang="ts">
  /* Full-screen view of a photo or an album on THIS device, meant to be mirrored
     (AirPlay Screen Mirroring, HDMI, second display). iPhones have no full-screen
     API for a page, so the fixed overlay is what fills the screen there. */
  import Icon from '../icons/Icon.svelte';
  import { displayFull } from '../media';
  import { SLIDE_MS, type CastSource } from '../cast.svelte';

  let { source, onClose }: { source: CastSource; onClose: () => void } = $props();

  const photos = $derived(source.photos.filter((p) => p.kind !== 'video'));
  let index = $state(0);
  let playing = $state(true);
  let controls = $state(true);
  let root: HTMLDivElement;

  const step = (d: number) => (index = (index + d + photos.length) % photos.length);

  // Hide the controls so that the TV shows only the photo.
  let hideTimer: ReturnType<typeof setTimeout>;
  function wake() {
    controls = true;
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => (controls = false), 3000);
  }

  $effect(() => {
    void index; // restart the delay after a manual step
    if (!playing || photos.length < 2) return;
    const t = setTimeout(() => step(1), SLIDE_MS);
    return () => clearTimeout(t);
  });

  // Fetch the next photo ahead so that the change is immediate.
  $effect(() => {
    if (photos.length > 1) new Image().src = displayFull(photos[(index + 1) % photos.length]);
  });

  $effect(() => {
    wake();
    let closed = false;
    root.requestFullscreen?.().catch(() => {});
    const onFullscreen = () => {
      if (!document.fullscreenElement) onClose();
    };
    document.addEventListener('fullscreenchange', onFullscreen);

    // Keep the screen on; the lock is lost whenever the page is hidden.
    let lock: WakeLockSentinel | undefined;
    const keepAwake = async () => {
      if (document.visibilityState !== 'visible') return;
      lock = await navigator.wakeLock?.request('screen').catch(() => undefined);
      if (closed) void lock?.release();
    };
    void keepAwake();
    document.addEventListener('visibilitychange', keepAwake);

    // Capture phase: the lightbox underneath listens to the same keys.
    const onKey = (e: KeyboardEvent) => {
      const act = {
        Escape: onClose,
        ArrowRight: () => step(1),
        ArrowLeft: () => step(-1),
        ' ': () => (playing = !playing),
      }[e.key];
      e.stopImmediatePropagation();
      if (!act) return;
      e.preventDefault();
      act();
    };
    window.addEventListener('keydown', onKey, true);

    return () => {
      closed = true;
      clearTimeout(hideTimer);
      void lock?.release();
      document.removeEventListener('visibilitychange', keepAwake);
      document.removeEventListener('fullscreenchange', onFullscreen);
      window.removeEventListener('keydown', onKey, true);
      if (document.fullscreenElement) void document.exitFullscreen().catch(() => {});
    };
  });
</script>

<div class="pk-show" class:is-idle={!controls} bind:this={root} role="dialog" aria-label={source.title} tabindex="-1" onpointermove={wake} onpointerdown={wake}>
  {#if photos.length}
    <img src={displayFull(photos[index])} alt={photos[index].title ?? photos[index].filename} />
  {/if}
  <div class="pk-show-bar">
    {#if photos.length > 1}
      <button onclick={() => step(-1)} aria-label="Previous photo"><Icon name="skip-back" size={20} /></button>
      <button onclick={() => (playing = !playing)} aria-label={playing ? 'Pause' : 'Play'}><Icon name={playing ? 'pause' : 'play'} size={20} /></button>
      <button onclick={() => step(1)} aria-label="Next photo"><Icon name="skip-forward" size={20} /></button>
    {/if}
    <button onclick={onClose} aria-label="Close"><Icon name="x" size={20} /></button>
  </div>
</div>

<style>
  .pk-show { position: fixed; inset: 0; z-index: 100; background: #000; outline: none; }
  .pk-show.is-idle { cursor: none; }
  .pk-show img { width: 100%; height: 100%; object-fit: contain; display: block; }
  .pk-show-bar { position: absolute; left: 50%; bottom: calc(20px + env(safe-area-inset-bottom)); transform: translateX(-50%); display: flex; gap: 4px; padding: 6px; border-radius: var(--radius-pill); background: rgba(0, 0, 0, 0.55); transition: opacity var(--dur-base) var(--ease-out); }
  .is-idle .pk-show-bar { opacity: 0; pointer-events: none; }
  .pk-show-bar button { width: 46px; height: 46px; display: grid; place-items: center; color: #fff; border-radius: var(--radius-pill); }
  .pk-show-bar button:hover { background: rgba(255, 255, 255, 0.15); }
</style>
