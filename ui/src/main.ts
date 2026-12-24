import { mount } from 'svelte'
import './styles/photon.css'
import App from './App.svelte'
import { initTheme } from './lib/theme.svelte'

initTheme()

const app = mount(App, {
  target: document.getElementById('app')!,
})

export default app
