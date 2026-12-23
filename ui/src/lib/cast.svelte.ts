/* Photon — show a photo or a whole album on a TV.

   Three ways, offered by CastModal:
   - Google Cast (Chromecast): the browser drives the TV. Google's SDK is only
     loaded when the user picks it.
   - DLNA (most smart TVs): the server drives the TV, no browser can.
   - Full-screen slideshow on this device, to mirror. This is the way to an Apple
     TV: Safari's AirPlay API only accepts <video> and <audio>, never images.

   The TV downloads each picture by itself, through temporary links minted by the
   server (POST /api/cast/sessions). It never receives the user's session token.
   The page advances an album, so casting stops when it is closed. */
import { dismiss, toast } from './toast.svelte';
import { api, API, type CastItem } from './api';
import { getToken } from './session';
import type { UIPhoto } from './media';

export interface CastSource {
  title: string;
  photos: UIPhoto[];
  /** Set for an album: the server then lists its photos itself. */
  albumId?: string;
}

export type CastTarget = { kind: 'google' } | { kind: 'dlna'; id: string; name: string };

interface Casting {
  target: CastTarget;
  screen: string;
  title: string;
  token: string;
  items: CastItem[];
  index: number;
  playing: boolean;
}

/** How long each photo of an album stays on screen. */
export const SLIDE_MS = 8000;
const SDK_TIMEOUT_MS = 10_000;

/** What is on the TV now, what is being offered, what plays full screen here. */
export const cast = $state<{
  current: Casting | null;
  request: CastSource | null;
  slideshow: CastSource | null;
}>({ current: null, request: null, slideshow: null });

const w = window as any;

export const isApple =
  /iPhone|iPad|iPod/.test(navigator.userAgent) ||
  (/Macintosh/.test(navigator.userAgent) && /Safari/.test(navigator.userAgent) && !/Chrom/.test(navigator.userAgent));

/** Google's sender only exists in Chromium browsers, and only on HTTPS pages
 *  (or localhost). Chrome on iOS is WebKit and has no `window.chrome` runtime. */
export const googleCastSupport: 'ok' | 'needs-https' | 'no' =
  !w.chrome || /iPhone|iPad|iPod|CriOS/.test(navigator.userAgent)
    ? 'no'
    : window.isSecureContext
      ? 'ok'
      : 'needs-https';

/* ---- Google Cast ---- */

let castSdk: Promise<boolean> | null = null;

function loadGoogleCast(): Promise<boolean> {
  castSdk ??= new Promise<boolean>((resolve) => {
    const s = document.createElement('script');
    const fail = () => {
      castSdk = null; // let the next click try again
      s.remove();
      resolve(false);
    };
    const timer = setTimeout(fail, SDK_TIMEOUT_MS);
    w.__onGCastApiAvailable = (ok: boolean) => {
      clearTimeout(timer);
      if (!ok) return fail();
      const { CastContext, CastContextEventType, SessionState } = w.cast.framework;
      const ctx = CastContext.getInstance();
      ctx.setOptions({
        receiverApplicationId: w.chrome.cast.media.DEFAULT_MEDIA_RECEIVER_APP_ID,
        autoJoinPolicy: w.chrome.cast.AutoJoinPolicy.ORIGIN_SCOPED,
      });
      // Stopped from the TV, a phone or the browser's own menu.
      ctx.addEventListener(CastContextEventType.SESSION_STATE_CHANGED, (e: any) => {
        if (e.sessionState === SessionState.SESSION_ENDED && cast.current?.target.kind === 'google') forget();
      });
      resolve(true);
    };
    s.src = 'https://www.gstatic.com/cv/js/sender/v1/cast_sender.js?loadCastFramework=1';
    s.async = true;
    s.onerror = () => {
      clearTimeout(timer);
      fail();
    };
    document.head.appendChild(s);
  });
  return castSdk;
}

const googleSession = () => w.cast?.framework?.CastContext.getInstance().getCurrentSession() ?? null;

/* ---- showing one picture ---- */

async function display(target: CastTarget, item: CastItem): Promise<void> {
  if (target.kind === 'dlna') {
    await api.castDlna(target.id, item.url, item.title);
    return;
  }
  const session = googleSession();
  if (!session) throw new Error('Chromecast disconnected');
  const { MediaInfo, GenericMediaMetadata, LoadRequest } = w.chrome.cast.media;
  // The default receiver displays images in 720p at most.
  const media = new MediaInfo(`${item.url}?w=1280&h=720`, 'image/jpeg');
  media.metadata = new GenericMediaMetadata();
  media.metadata.title = item.title;
  const error = await session.loadMedia(new LoadRequest(media));
  if (error) throw new Error(String(error));
}

/* ---- slideshow clock ----
   In a worker: browsers slow the timers of a background tab down to one a minute,
   and the tab is in the background as soon as the user does something else. */

let clock: Worker | null = null;

function setClock(ms: number) {
  if (!clock) {
    if (!ms) return;
    const src = 'let t;onmessage=(e)=>{clearInterval(t);if(e.data)t=setInterval(()=>postMessage(0),e.data)}';
    const url = URL.createObjectURL(new Blob([src], { type: 'text/javascript' }));
    clock = new Worker(url);
    URL.revokeObjectURL(url);
    clock.onmessage = () => {
      if (!busy) void castStep(1);
    };
  }
  clock.postMessage(ms);
}

const restartClock = () => {
  const c = cast.current;
  setClock(c?.playing && c.items.length > 1 ? SLIDE_MS : 0);
};

/* ---- session ---- */

/** Hosts that mean "this very machine", hence the TV itself when the TV reads them. */
const isLoopback = (url: string) => /^(localhost|127\..*|\[::1\])$/.test(new URL(url).hostname);

async function openSession(source: CastSource): Promise<{ token: string; items: CastItem[] }> {
  const s = await api.castSession(
    source.albumId ? { album_id: source.albumId } : { photo_ids: source.photos.map((p) => p.id) },
  );
  const base = new URL(s.base_url ?? API, location.href).href.replace(/\/$/, '');
  if (isLoopback(base)) {
    void endSession(s.token);
    throw new Error(
      `A TV cannot reach ${base}. Use the server's network address in VITE_API_URL, or set PHOTON_PUBLIC_URL.`,
    );
  }
  return { token: s.token, items: s.items.map((i) => ({ ...i, url: base + i.url })) };
}

const endSession = (token: string) => api.castEnd(token).catch(() => {});

/** Drop the current cast without touching the TV. */
function forget() {
  if (!cast.current) return;
  void endSession(cast.current.token);
  cast.current = null;
  setClock(0);
}

/** Cast button: reuse the screen already connected, otherwise ask which one. */
export function requestCast(source: CastSource) {
  if (cast.current) void startCast(source, cast.current.target);
  else cast.request = source;
}

export async function startCast(source: CastSource, target: CastTarget): Promise<boolean> {
  const connecting = toast({ tone: 'loading', icon: 'cast', message: 'Connecting to the screen…', duration: 0 });
  let token: string | null = null;
  try {
    const [opened, sdk] = await Promise.all([
      openSession(source),
      target.kind === 'google' ? loadGoogleCast() : true,
    ]);
    token = opened.token;
    if (!sdk) throw new Error('Google Cast could not be loaded. Is this browser online?');
    if (target.kind === 'google' && !googleSession()) {
      try {
        await w.cast.framework.CastContext.getInstance().requestSession(); // the browser's device picker
      } catch (e) {
        void endSession(token);
        if (e !== 'cancel') toast({ tone: 'error', icon: 'cast', message: 'No Chromecast found on this network.' });
        return false;
      }
    }
    await display(target, opened.items[0]);
    const previous = cast.current?.token;
    cast.current = {
      target,
      screen: target.kind === 'dlna' ? target.name : (googleSession()?.getCastDevice()?.friendlyName ?? 'Chromecast'),
      title: source.title,
      token,
      items: opened.items,
      index: 0,
      playing: opened.items.length > 1,
    };
    if (previous) void endSession(previous);
    failures = 0;
    restartClock();
    return true;
  } catch (e) {
    if (token) void endSession(token);
    const message = e instanceof Error ? e.message : String(e);
    toast({
      tone: 'error',
      icon: 'cast',
      title: 'Could not cast',
      message: message.startsWith('404') ? 'Nothing here can be shown on a TV.' : message,
      duration: 8000,
    });
    return false;
  } finally {
    dismiss(connecting);
  }
}

let busy = false;
let failures = 0;

/** Show the next (+1) or previous (-1) photo; loops around. */
export async function castStep(delta: 1 | -1): Promise<void> {
  const c = cast.current;
  if (!c || busy) return;
  busy = true;
  const index = (c.index + delta + c.items.length) % c.items.length;
  try {
    await display(c.target, c.items[index]);
    failures = 0;
  } catch (e) {
    console.warn('cast failed', e);
    failures++;
  } finally {
    busy = false;
  }
  if (cast.current?.token !== c.token) return; // stopped or replaced meanwhile
  cast.current.index = index;
  // One unreadable photo is skipped; several in a row mean the screen is gone.
  if (failures >= 3) {
    forget();
    toast({ tone: 'error', icon: 'cast', message: `${c.screen} no longer responds.` });
    return;
  }
  restartClock();
}

export function castTogglePlay() {
  if (!cast.current) return;
  cast.current.playing = !cast.current.playing;
  restartClock();
}

export async function stopCast(): Promise<void> {
  const target = cast.current?.target;
  forget();
  if (target?.kind === 'google') googleSession()?.endSession(true);
  else if (target) await api.castDlnaStop(target.id).catch(() => {});
}

// Page closed: nobody advances the album any more, so its links must not outlive it.
window.addEventListener('pagehide', (e) => {
  if (e.persisted || !cast.current) return;
  void fetch(`${API}/api/cast/sessions/${cast.current.token}`, {
    method: 'DELETE',
    keepalive: true,
    headers: { authorization: `Bearer ${getToken()}` },
  });
});
