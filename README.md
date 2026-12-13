<p align="center"><img src="recursos/icono.png" width="112" alt="Icono de Hialo"></p>

# Hialo

**Hialo** (del griego *hyalos*, vidrio) es un explorador de archivos para Windows hecho en **Rust** con **Tauri 2** y una interfaz en **TypeScript**. Está pensado para ser rápido con carpetas enormes y muy personalizable.

## Características

- **Pestañas y vista dividida**: arrastra una pestaña al borde de un panel para dividir la vista (izquierda, derecha, arriba o abajo), a otra tira de pestañas para moverla, o fuera de la ventana para abrirla en una ventana nueva. Los separadores se redimensionan arrastrando (doble clic para centrar). La disposición se restaura al reabrir.
- **Tamaño de archivos y carpetas**: el tamaño de cada carpeta se calcula en segundo plano, en paralelo y con caché, sin bloquear la interfaz.
- **Filtros**: por tipo, tamaño, fecha de modificación y nombre, y orden por nombre, fecha, tamaño o tipo.
- **Carpetas fijadas** en el lateral: arrástralas a la sección *Fijados* o usa «Fijar en el lateral»; se reordenan arrastrando.
- **Arrastrar y soltar**: entre carpetas, paneles, el lateral, la ruta o las pestañas (Ctrl para copiar), y **desde otras aplicaciones** hacia Hialo (como el Explorador: en la misma unidad mueve, entre unidades copia).
- **Deshacer y rehacer** (Ctrl+Z / Ctrl+Y) para copiar, mover, renombrar, crear y eliminar. Nada se borra de forma definitiva: eliminar va a la papelera y deshacerlo la restaura.
- **Operaciones en segundo plano** con progreso, pausa y cancelación; la ventana nunca se bloquea.
- **Carpetas enormes**: las primeras 2.000 entradas aparecen en unos 20 ms aunque la carpeta tenga 100.000 archivos.
- **Refresco automático** cuando otra aplicación cambia una carpeta abierta.
- **Agrupar** por tipo, fecha o tamaño, y **carpetas recientes** en el lateral.
- **Búsqueda instantánea** con índice persistente: búsqueda difusa por nombre (menos de 30 ms en un millón de archivos) con las letras resaltadas, filtros por extensión y carpeta, y orden por relevancia.
- **Búsqueda dentro de archivos** (texto, código, Markdown y PDF) con fragmentos resaltados (botón «Aa» en la búsqueda).
- **Paleta de comandos** (Ctrl+K): acciones, lugares y archivos en un solo cuadro.
- **Vista previa** (Alt+P) y **vista rápida** a pantalla completa (Espacio, ← y → para recorrer): imágenes, PDF, Markdown, código con resaltado de sintaxis, audio y video.
- **Galería** con miniaturas grandes generadas por Rust y guardadas en caché.
- **Mapa de uso de disco** (Ctrl+Shift+M): treemap interactivo para ver qué ocupa más, entrar en carpetas y enviar a la papelera desde ahí.
- **Etiquetas y colecciones**: un archivo puede tener varias etiquetas de color y estar en varias colecciones sin duplicarse; siguen al archivo aunque se mueva o se renombre.
- **Espacios de trabajo**: guarda pestañas y paneles y vuelve a ellos con un clic.
- **Reglas** (condición → acción) con simulación antes de aplicar y modo automático para carpetas como Descargas.
- **Duplicados** por tamaño y BLAKE3, con revisión de qué copia conservar antes de enviar el resto a la papelera.
- **Renombrado masivo** (F2 con varios elementos): plantillas, contador, buscar y reemplazar con expresiones regulares y vista previa.
- **Git**: rama actual, commits por subir o bajar y el estado de cada archivo (M, A, U, D, !) en la lista; diff rápido con clic derecho › «Ver cambios».
- **Terminal integrada** (Ctrl+`): PowerShell, cmd o tu shell bajo los paneles; sigue la carpeta que estás viendo sin interrumpir un programa en marcha.
- **Limpieza de proyectos**: detecta proyectos Node, Rust, Python, Java, .NET y Flutter y muestra cuánto ocupan `node_modules`, `target`, cachés y compilaciones; se envían a la papelera y se pueden recuperar.
- **Abrir en mi editor** (Ctrl+Shift+E): VS Code, Cursor, Zed… o el que configures, con sus argumentos.
- **Historial de versiones** por carpeta: cada cambio se guarda solo (sin duplicar contenido), con diff frente al archivo actual, restaurar y recuperar archivos borrados.
- **Bóveda cifrada**: carpetas `.boveda` cifradas con XChaCha20-Poly1305 y Argon2id; se bloquean solas tras 10 minutos. Si olvidas la contraseña no hay forma de recuperarla.
- **Sincronizar con otra unidad**: compara antes de copiar, eliges qué aplicar y lo reemplazado queda en una carpeta de respaldo del destino durante 30 días.
- **Atajos configurables** (Ajustes › Teclado): cambia cualquier atajo, con aviso de conflictos, y **modo Vim** opcional (`j/k`, `gg`, `yy`, `dd`, `p`…).
- **Temas**: ocho temas listos (incluido alto contraste) y exportar o importar tu tema como JSON.
- **Plugins** en WebAssembly aislado: añaden acciones al menú contextual sin acceso a archivos, red ni sistema; ver [docs/PLUGINS.md](docs/PLUGINS.md).
- **IA con Claude** (opcional, apagada por defecto): pregunta en lenguaje natural sobre una carpeta («¿dónde están las facturas de 2024?»), pide un plan para organizarla, nombres nuevos o el resumen de un archivo. Usa tu propia clave de API, guardada en el Administrador de credenciales de Windows; solo ve las carpetas que autorices, te enseña el texto exacto antes de enviarlo, tiene un límite de gasto mensual y lo que propone lo apruebas tú (con deshacer).
- **Personalización**: tema oscuro/claro/sistema, color de acento, cinco superficies de color, redondeo de esquinas, densidad, animaciones y más.

## Rendimiento

- El listado, el orden (natural, en paralelo con Rayon en carpetas grandes), los filtros y la búsqueda (jwalk) se hacen en Rust; la interfaz solo pinta.
- La lista está **virtualizada**: solo existen en pantalla las filas visibles, así 100 000 archivos se desplazan con fluidez.
- Las operaciones de disco van fuera del hilo principal; las miniaturas se generan en paralelo y se guardan en caché en disco.
- Compilación de release con LTO, `codegen-units = 1` y `panic = "unwind"` (un PDF dañado no puede cerrar la app).

## Atajos

| Atajo | Acción |
| --- | --- |
| Ctrl+T / Ctrl+W / Ctrl+Tab | Nueva pestaña / cerrar / siguiente |
| Ctrl+\\ / Ctrl+Shift+\\ | Dividir a la derecha / abajo |
| Ctrl+N | Ventana nueva |
| Ctrl+L / Ctrl+F | Escribir ruta / buscar |
| Alt+← / Alt+→ / Alt+↑ | Atrás / adelante / subir |
| F2 / Supr / Ctrl+Shift+N | Renombrar / papelera / nueva carpeta |
| Espacio / Alt+P | Vista rápida / panel de vista previa |
| Ctrl+Z / Ctrl+Y | Deshacer / rehacer |
| Ctrl+K | Paleta de comandos |
| Ctrl+Shift+M | Mapa de uso de disco |
| Ctrl+` | Mostrar u ocultar la terminal |
| Ctrl+Shift+E | Abrir en mi editor |
| F5 | Actualizar |

## Desarrollo

Requisitos en Windows: [Rust](https://rustup.rs), [Node.js 20+](https://nodejs.org), WebView2 (incluido en Windows 11) y Visual Studio Build Tools con C++.

```powershell
npm install
npm run tauri dev      # desarrollo con recarga en caliente
npm run tauri build    # instalador en target\release\bundle
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

La interfaz también se puede abrir en un navegador con `npm run dev`: usa un sistema de archivos simulado (`crates/app/ui/src/mock.ts`).

La configuración se guarda en `%APPDATA%\kevinJ1910\Hialo\config\config.toml` y el registro de diagnóstico en `%LOCALAPPDATA%\kevinJ1910\Hialo\data\registros\hialo.log` (nivel con `HIALO_LOG=debug`).

## Arquitectura

Workspace de Cargo con seis crates. Solo `app` conoce Tauri; el resto se prueba por separado.

| Crate | Contenido |
| --- | --- |
| `crates/core` | modelo, listado con caché, filtros, orden natural, tamaños de carpetas, operaciones, configuración TOML |
| `crates/indexer` | índice de nombres (SQLite + búsqueda difusa), búsqueda en contenido (tantivy) y vigilancia de carpetas |
| `crates/platform` | sistema operativo detrás del trait `Sistema`: unidades, carpetas conocidas, papelera, abrir |
| `crates/ai` | integración con Claude (fase 7), apagada por defecto |
| `crates/plugins` | plugins WASM con permisos (fase 8) |
| `crates/app` | Tauri: comandos, ventanas, miniaturas, registro; la interfaz TypeScript está en `crates/app/ui` |

Las decisiones de arquitectura y la justificación de cada dependencia están en [`docs/DECISIONES.md`](docs/DECISIONES.md).

## Versiones

Cada etiqueta `vX.Y.Z` publica automáticamente una [Release](../../releases) con el instalador para Windows.
