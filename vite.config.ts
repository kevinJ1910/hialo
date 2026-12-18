import { defineConfig } from 'vite';
import { fileURLToPath } from 'node:url';
import solid from 'vite-plugin-solid';
import { readFileSync } from 'node:fs';

const paquete = JSON.parse(readFileSync(new URL('./package.json', import.meta.url), 'utf-8')) as { version: string };

// La interfaz vive en crates/app/ui. Configuración recomendada por Tauri: puerto fijo y sin limpiar la consola.
export default defineConfig({
  root: fileURLToPath(new URL('./crates/app/ui', import.meta.url)),
  plugins: [solid()],
  clearScreen: false,
  // Versión de Hialo para la interfaz (Ajustes › Actualizaciones).
  define: { __VERSION__: JSON.stringify(paquete.version) },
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
