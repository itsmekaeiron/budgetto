import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'
import brand from './src-tauri/tauri.conf.json' with { type: 'json' }

export default defineConfig({
  plugins: [vue(), { name: 'brand-title', transformIndexHtml: (html) => html.replace('%NAME%', brand.productName) }],
  define: { __APP_NAME__: JSON.stringify(brand.productName) },
  server: { port: 5317, strictPort: true },
  // Fonts stay as files: the content policy refuses embedded ones.
  build: { target: 'es2022', assetsInlineLimit: 0 },
  clearScreen: false,
})
