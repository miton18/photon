import { defineConfig } from 'vite'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import { themes } from './vite-themes.ts'

// https://vite.dev/config/
export default defineConfig({
  plugins: [svelte(), themes()],
})
