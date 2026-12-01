import { mount } from 'svelte'
import App from './App.svelte'
import './styles/global.css'
import { settings } from './lib/stores/settings.svelte'

settings.startThemeSync()

const app = mount(App, { target: document.getElementById('app')! })

export default app
