/* Photon — locally drawn stand-ins for missing pictures, as SVG data URIs.
   Nothing here may touch the network: a placeholder must never tell a third
   party that someone is looking at this library. */

const svgUri = (w: number, h: number, body: string) =>
  `data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${body}</svg>`,
  )}`;

/** Stable 32-bit hash (FNV-1a), so an item always gets the same picture. */
function hash(key: string | number): number {
  let h = 0x811c9dc5;
  for (const c of String(key)) h = Math.imul(h ^ c.charCodeAt(0), 0x01000193);
  return h >>> 0;
}

/** An abstract dusk landscape whose colours and horizon derive from `key`. */
export function placeholderImage(key: string | number, w = 400, h = 400): string {
  const n = hash(key);
  const hue = n % 360;
  const horizon = h * (0.55 + ((n >>> 9) % 20) / 100);
  const sunX = w * (0.2 + ((n >>> 14) % 60) / 100);
  const hill = (y: number, bend: number, light: number) =>
    `<path d="M0 ${y}Q${w * 0.3} ${y - bend} ${w * 0.55} ${y}T${w} ${y - bend / 2}V${h}H0Z" fill="hsl(${hue},32%,${light}%)"/>`;
  return svgUri(
    w,
    h,
    `<linearGradient id="g" x2="0" y2="1"><stop stop-color="hsl(${hue},38%,34%)"/>` +
      `<stop offset="1" stop-color="hsl(${(hue + 45) % 360},52%,66%)"/></linearGradient>` +
      `<rect width="${w}" height="${h}" fill="url(#g)"/>` +
      `<circle cx="${sunX}" cy="${horizon - h * 0.16}" r="${Math.min(w, h) * 0.07}" fill="#fff" opacity=".7"/>` +
      hill(horizon, h * 0.14, 30) +
      hill(horizon + h * 0.16, h * 0.1, 20),
  );
}

/** A coloured disc-ready square with the person's initial. */
export function placeholderAvatar(name: string): string {
  const initial = (/[\p{L}\p{N}]/u.exec(name)?.[0] ?? '?').toUpperCase();
  return svgUri(
    64,
    64,
    `<rect width="64" height="64" fill="hsl(${hash(name) % 360},42%,42%)"/>` +
      `<text x="32" y="33" fill="#fff" font-family="system-ui,sans-serif" font-size="30" font-weight="600" text-anchor="middle" dominant-baseline="central">${initial}</text>`,
  );
}
