import { defineConfig } from 'vite';
import { fileURLToPath } from 'node:url';
import solid from 'vite-plugin-solid';

// La interfaz vive en crates/app/ui. Configuración recomendada por Tauri: puerto fijo y sin limpiar la consola.
export default defineConfig({
  root: fileURLToPath(new URL('./crates/app/ui', import.meta.url)),
  plugins: [solid()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ['**/target/**', '**/*.rs'] } },
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'chrome110',
    minify: 'esbuild',
    sourcemap: false,
  },
});
