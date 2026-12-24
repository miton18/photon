/* Photon — the theme, attached to the ACCOUNT and followed by all its devices.

   `themes.json` is the single source of identifiers and colours; `vite-themes.ts`
   turns it into CSS, and `data-theme` on <html> selects one.

   A choice applies at once and is kept in this browser, then sent to the server.
   Each choice carries the time it was made: the most recent one wins, so a phone
   that comes back online with an older choice does not undo a newer one. */
import { api, type ThemeChoice } from './api';
import catalog from './themes.json';

export const THEMES = catalog.themes;
export type Theme = (typeof THEMES)[number];

/** Theme shown last in this browser: used before sign-in, read by index.html. */
const DEVICE_KEY = 'photon_theme';
const accountKey = (userId: string) => `${DEVICE_KEY}:${userId}`;

/** While the server has not confirmed the choice, how often to try again. */
const RETRY_MS = 30_000;

interface Saved extends ThemeChoice {
  /** Chosen here, not yet confirmed by the server. */
  pending: boolean;
}

/** An unknown identifier (a theme added by a newer version) shows the default. */
const resolve = (id: string | null): Theme =>
  THEMES.find((t) => t.id === id) ?? THEMES.find((t) => t.id === catalog.default)!;

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
function write(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Storage full or refused: the theme still applies for this visit.
  }
}
function readSaved(userId: string): Saved | null {
  try {
    return JSON.parse(read(accountKey(userId)) ?? 'null');
  } catch {
    return null;
  }
}

export const theme = $state<{ current: Theme; synced: boolean }>({
  current: resolve(read(DEVICE_KEY)),
  synced: false,
});

let userId: string | null = null;
let saved: Saved | null = null;

function paint(next: Theme, fade = false) {
  write(DEVICE_KEY, next.id);
  const apply = () => (document.documentElement.dataset.theme = next.id);
  const changed = next.id !== theme.current.id;
  theme.current = next;
  if (fade && changed && document.startViewTransition && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
    document.startViewTransition(apply);
  } else {
    apply();
  }
}

function keep(next: Saved) {
  saved = next;
  if (userId) write(accountKey(userId), JSON.stringify(next));
}

/** Follow the theme of the signed-in account (not of an account an admin views). */
export function followTheme(id: string) {
  userId = id;
  saved = readSaved(id);
  theme.synced = false;
  if (saved) paint(resolve(saved.theme));
  void sync();
}

/** Signed out: keep the look, stop syncing. */
export function unfollowTheme() {
  userId = null;
  saved = null;
}

export function chooseTheme(id: string) {
  // Later than the last known choice even if this device's clock runs behind.
  const chosen_at = Math.max(Date.now(), (saved?.chosen_at ?? 0) + 1);
  keep({ theme: id, chosen_at, pending: true });
  theme.synced = false;
  paint(resolve(id), true);
  void sync();
}

let syncing = false;
async function sync() {
  if (syncing || !userId) return;
  syncing = true;
  const account = userId;
  const sent = saved;
  let answered = false;
  try {
    const kept =
      sent?.pending && sent.theme && sent.chosen_at
        ? await api.putTheme(sent.theme, sent.chosen_at)
        : await api.theme();
    answered = true;
    // Ignore the answer if a new choice, or another account, came meanwhile.
    if (account === userId && sent === saved) {
      keep({ ...kept, pending: false });
      paint(resolve(kept.theme), true);
      theme.synced = true;
    }
  } catch {
    // Unreachable, or too old to know about themes: the choice stays pending.
    if (account === userId) theme.synced = false;
  } finally {
    syncing = false;
  }
  if (answered && userId && !theme.synced) void sync();
}

export function initTheme() {
  paint(theme.current);
  window.addEventListener('online', sync);
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') void sync();
  });
  setInterval(() => {
    if (!theme.synced) void sync();
  }, RETRY_MS);
  // Another tab of this browser changed the theme of the same account.
  window.addEventListener('storage', (e) => {
    if (!userId || e.key !== accountKey(userId)) return;
    saved = readSaved(userId);
    if (!saved) return;
    theme.synced = !saved.pending;
    paint(resolve(saved.theme));
  });
}
