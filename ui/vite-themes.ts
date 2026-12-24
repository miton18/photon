import type { Plugin } from 'vite'
import catalog from './src/lib/themes.json' with { type: 'json' }

/** Key of themes.json -> CSS variable (`accentText` -> `--accent-text`). */
function cssVar(key: string): string {
  if (key === 'accentSoftBorder') return '--accent-soft-bd'
  return '--' + key.replace(/[A-Z]|\d+/g, (c) => '-' + c.toLowerCase())
}

function themesCss(): string {
  return catalog.themes
    .map(({ id, name: _name, mode, ...colors }) => {
      const scope = `[data-theme='${id}']`
      const vars = Object.entries(colors).map(([key, value]) => `${cssVar(key)}:${value}`)
      // The default also covers a page, or an identifier, without a known theme.
      return `${id === catalog.default ? `:root,${scope}` : scope}{color-scheme:${mode};${vars.join(';')}}`
    })
    // The default comes first: at equal specificity, the chosen theme must win.
    .sort((a, b) => Number(b.startsWith(':root')) - Number(a.startsWith(':root')))
    .join('\n')
}

/**
 * Puts the palettes of themes.json in the page itself, and restores the last theme
 * of this browser before the first paint, so that no other theme flashes by.
 */
export function themes(): Plugin {
  return {
    name: 'photon-themes',
    transformIndexHtml: () => [
      { tag: 'style', children: themesCss(), injectTo: 'head' },
      {
        tag: 'script',
        children: `try{document.documentElement.dataset.theme=localStorage.getItem('photon_theme')||''}catch{}`,
        injectTo: 'head',
      },
    ],
  }
}
