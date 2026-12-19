<p align="center"><img src="recursos/icono.png" width="112" alt="Icono de Hialo"></p>

<h1 align="center">Hialo</h1>

<p align="center">
  Un explorador de archivos rápido, moderno y muy personalizable para Windows.<br>
  Hecho con <b>Rust</b> y <b>Tauri 2</b>. Gratis y de código abierto.
</p>

<p align="center">
  <a href="../../releases/latest"><b>⬇ Descargar para Windows</b></a> ·
  <a href="https://youtu.be/tPK9wD64UDY"><b>▶ Ver el video</b></a> ·
  <a href="#características">Características</a> ·
  <a href="#compilar-desde-el-código">Compilar</a> ·
  <a href="#contribuir">Contribuir</a>
</p>

<p align="center"><img src="docs/capturas/principal.png" alt="Ventana principal de Hialo con la lista de archivos y la vista previa de un documento Markdown"></p>

<p align="center">
  <a href="https://youtu.be/tPK9wD64UDY"><img src="https://img.youtube.com/vi/tPK9wD64UDY/maxresdefault.jpg" width="640" alt="Video de presentación de Hialo en YouTube"></a><br>
  <sub>▶ <a href="https://youtu.be/tPK9wD64UDY">Mira Hialo en acción en YouTube</a></sub>
</p>

**Hialo** (del griego *hyalos*, vidrio) quiere ser lo que el Explorador de Windows podría ser: abre carpetas con 100 000 archivos al instante, busca en todo el disco mientras escribes, nunca se congela al copiar y deja que lo adaptes a tu gusto. Todo el trabajo pesado se hace en Rust; la interfaz solo pinta.

## Descargar e instalar

1. Entra en [**Releases**](../../releases/latest) y descarga el archivo que termina en **`x64-setup.exe`**.
2. Ábrelo y sigue el asistente. No necesita permisos de administrador: se instala solo para tu usuario.
3. Busca **Hialo** en el menú Inicio.

> **¿Windows muestra «Windows protegió tu PC»?** Pasa con las aplicaciones nuevas que aún no tienen firma de código. Haz clic en **Más información › Ejecutar de todas formas**. Si prefieres no hacerlo, puedes [compilar Hialo tú mismo](#compilar-desde-el-código).

**Requisitos:** Windows 10 u 11 de 64 bits. Hialo usa WebView2, que ya viene con Windows 11; en Windows 10 el instalador lo descarga si falta.

También hay un paquete **`.msi`** para instalaciones administradas en empresas o colegios.

Para desinstalar, usa *Configuración › Aplicaciones* como con cualquier otro programa.

## Capturas

| | |
| --- | --- |
| ![Dos paneles lado a lado con carpetas distintas](docs/capturas/vista-dividida.png) | ![Galería de fotos con miniaturas y panel de detalles](docs/capturas/galeria.png) |
| **Vista dividida**: trabaja con dos carpetas a la vez y arrastra entre ellas. | **Galería** con miniaturas generadas en Rust y guardadas en caché. |
| ![Foto a pantalla completa con flechas para pasar a la siguiente](docs/capturas/vista-rapida.png) | ![Mapa de bloques de colores que muestra qué carpetas ocupan más espacio](docs/capturas/mapa-de-uso.png) |
| **Vista rápida** con la barra espaciadora, como en macOS. | **Mapa de uso de disco** para encontrar lo que ocupa espacio. |
| ![Cuadro de búsqueda con resultados de archivos de todo el disco](docs/capturas/paleta.png) | ![Panel de personalización con temas, colores y redondeo de esquinas](docs/capturas/personalizacion.png) |
| **Paleta de comandos** (Ctrl+K): acciones, lugares y archivos en un solo cuadro. | **Temas y colores**: ocho temas, color de acento, superficies, esquinas y densidad. |

## Características

### Navegar
- **Pestañas y vista dividida**: arrastra una pestaña al borde de un panel para dividir (izquierda, derecha, arriba o abajo) o fuera de la ventana para abrirla en otra. La disposición se recuerda al reabrir.
- **Selección con el ratón**: arrastra desde un espacio libre (o, en la lista, desde las columnas de fecha, tipo o tamaño) para seleccionar varios archivos y carpetas con un rectángulo. Con Shift amplías la selección y con Ctrl inviertes lo que tocas; Esc cancela.
- **Carpetas enormes sin esperas**: las primeras 2000 entradas aparecen en unos 20 ms aunque la carpeta tenga 100 000 archivos, y la lista se desplaza con fluidez.
- **Tamaño real de las carpetas**, calculado en segundo plano sin bloquear nada.
- **Filtros** por tipo, tamaño, fecha y nombre; **agrupar** por tipo, fecha o tamaño.
- **Carpetas fijadas** y **recientes** en el lateral, y **espacios de trabajo** para guardar pestañas y paneles y volver a ellos con un clic.
- **Refresco automático** cuando otra aplicación cambia una carpeta abierta.

### Buscar
- **Búsqueda instantánea** en todo el disco con un índice propio: tolera errores de escritura y resalta las letras encontradas.
- **Búsqueda dentro de archivos** (texto, código, Markdown y PDF) con fragmentos resaltados.
- **Paleta de comandos** (Ctrl+K) para hacer cualquier cosa desde el teclado.

### Ver
- **Vista previa** (Alt+P) y **vista rápida** a pantalla completa (Espacio): imágenes, PDF, documentos de Word (.docx), hojas de Excel (.xlsx), Markdown, código con resaltado de sintaxis, audio y video.
- **Galería** de miniaturas grandes.
- **Mapa de uso de disco** (Ctrl+Shift+M) para ver qué ocupa más y enviarlo a la papelera desde ahí.

### Mover y ordenar con tranquilidad
- **Arrastrar y soltar** entre carpetas, paneles, pestañas y el lateral, y también **desde otras aplicaciones**.
- **Deshacer y rehacer** (Ctrl+Z / Ctrl+Y) para copiar, mover, renombrar, crear y eliminar. Eliminar va a la papelera y deshacerlo lo restaura.
- **Operaciones en segundo plano** con progreso, pausa y cancelación.
- **Comprimir y extraer `.zip`** desde el menú contextual (Alt+Z / Alt+X): comprime archivos y carpetas en un `.zip` junto a ellos y extrae cada `.zip` en una carpeta nueva. Nunca sobrescribe nada, y Ctrl+Z lo deshace.
- **Etiquetas de color y colecciones**: un archivo puede estar en varias colecciones sin duplicarse, y las etiquetas lo siguen aunque lo muevas.
- **Reglas automáticas** (por ejemplo, «los PDF de Descargas van a Documentos»), con simulación antes de aplicarlas.
- **Duplicados**: los encuentra por contenido y te deja elegir qué copia conservar.
- **Renombrado masivo** (F2 con varios elementos) con plantillas, contador, expresiones regulares y vista previa.

### Para programadores
- **Git**: rama, commits pendientes y estado de cada archivo en la lista, con diff rápido.
- **Terminal integrada** (Ctrl+`) que sigue la carpeta que estás viendo. Ctrl+C copia lo seleccionado (sin selección, interrumpe), Ctrl+V pega y el clic derecho copia o pega, como en la consola de Windows.
- **Limpieza de proyectos**: muestra cuánto ocupan `node_modules`, `target`, cachés y compilaciones, y los envía a la papelera.
- **Menú contextual completo**: además de lo propio de Hialo, *Abrir con*, *Propiedades* (Alt+Intro), *Establecer como fondo de escritorio*, *Imprimir*, *Ejecutar como administrador*, *Copiar ruta* (Ctrl+Shift+C; sin nada seleccionado, la de la carpeta abierta), *Copiar como ruta entre comillas*, *Crear acceso directo* y *Más opciones de Windows…*, con todo lo que el sistema y tus programas añaden al menú del Explorador (PowerRename, Compartir, Enviar a…).
- **Abrir en mi editor** (Ctrl+Shift+E): VS Code, Antigravity, Cursor, Windsurf, Zed o el que configures. Los encuentra aunque el instalador no los haya añadido al PATH.

### Proteger tus archivos
- **Historial de versiones** por carpeta: cada cambio se guarda solo, con diff, restaurar y recuperar archivos borrados.
- **Bóveda cifrada**: carpetas cifradas con XChaCha20-Poly1305 y Argon2id que se bloquean solas. Si olvidas la contraseña, no hay forma de recuperarla.
- **Sincronizar con otra unidad**: compara antes de copiar y guarda lo reemplazado durante 30 días.

### Hacerlo tuyo
- **Temas**: ocho temas listos (incluido alto contraste), modo oscuro, claro o del sistema, color de acento, superficies, redondeo de esquinas, densidad y animaciones. Exporta o importa tu tema como JSON.
- **Atajos configurables** con aviso de conflictos y **modo Vim** opcional (`j/k`, `gg`, `yy`, `dd`, `p`…).
- **Plugins** en WebAssembly aislado que añaden acciones al menú contextual. Consulta [docs/PLUGINS.md](docs/PLUGINS.md).
- **Actualizaciones desde la app**: Hialo avisa cuando hay una versión nueva y la instala con un clic (*Ajustes › Actualizaciones*), sin tener que ir a GitHub a descargarla.

### IA con Claude (opcional)
Viene **apagada**. Si la activas, puedes preguntar en lenguaje natural sobre una carpeta («¿dónde están las facturas de 2024?»), pedir un plan para organizarla, nombres nuevos o el resumen de un archivo.

- Usa **tu propia clave de API de Anthropic**, guardada en el Administrador de credenciales de Windows, nunca en un archivo.
- Solo ve las carpetas que tú autorices y te muestra el texto exacto antes de enviarlo.
- Tiene un límite de gasto mensual que tú decides.
- Nunca cambia nada por su cuenta: cada propuesta pasa por tu aprobación y se puede deshacer.

## Privacidad

Hialo funciona sin conexión y no envía datos de uso. El índice de búsqueda, las miniaturas y la configuración se quedan en tu equipo. Lo único que sale a internet es lo que tú envíes a la IA, si la activas.

## Atajos principales

| Atajo | Acción |
| --- | --- |
| Ctrl+T / Ctrl+W / Ctrl+Tab | Nueva pestaña / cerrar / siguiente |
| Ctrl+\\ / Ctrl+Shift+\\ | Dividir a la derecha / abajo |
| Ctrl+N | Ventana nueva |
| Ctrl+L / Ctrl+F | Escribir ruta / buscar |
| Alt+← / Alt+→ / Alt+↑ | Atrás / adelante / subir (también con los botones laterales del ratón) |
| F2 / Supr / Ctrl+Shift+N | Renombrar / papelera / nueva carpeta |
| Alt+Z / Alt+X | Comprimir en `.zip` / extraer `.zip` aquí |
| Espacio / Alt+P | Vista rápida / panel de vista previa |
| Ctrl+Z / Ctrl+Y | Deshacer / rehacer |
| Ctrl+K | Paleta de comandos |
| Ctrl+Shift+M | Mapa de uso de disco |
| Ctrl+` | Mostrar u ocultar la terminal |
| Ctrl+Shift+E | Abrir en mi editor |
| Ctrl+Shift+C | Copiar ruta |
| Alt+Intro | Propiedades |
| F5 | Actualizar |

Todos se pueden cambiar en *Ajustes › Teclado*.

## Compilar desde el código

Necesitas [Rust](https://rustup.rs), [Node.js 20 o superior](https://nodejs.org) y, en Windows, Visual Studio Build Tools con la carga de trabajo de C++.

```powershell
git clone https://github.com/kevinJ1910/hialo.git
cd hialo
npm install
npm run tauri dev      # abre la app con recarga en caliente
npm run tauri build    # crea el instalador en target\release\bundle
```

Antes de enviar cambios:

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run typecheck
```

La interfaz también se puede abrir en un navegador con `npm run dev`. En ese modo usa un sistema de archivos simulado (`crates/app/ui/src/mock.ts`), útil para trabajar en el diseño sin compilar Rust.

Hialo está pensado para Windows, pero también compila y arranca en Linux, lo que sirve para desarrollar y hacer pruebas.

**Dónde guarda sus datos:** la configuración está en `%APPDATA%\kevinJ1910\Hialo\config\config.toml` y el registro de diagnóstico en `%LOCALAPPDATA%\kevinJ1910\Hialo\data\registros\hialo.log`. Para un registro más detallado, arranca con la variable `HIALO_LOG=debug`.

## Arquitectura

Es un workspace de Cargo con seis crates. Solo `app` conoce Tauri; el resto se prueba por separado.

| Crate | Contenido |
| --- | --- |
| `crates/core` | Modelo, listado con caché, filtros, orden natural, tamaños de carpetas, operaciones y configuración |
| `crates/indexer` | Índice de nombres (SQLite y búsqueda difusa), búsqueda en contenido (tantivy) y vigilancia de carpetas |
| `crates/platform` | Todo lo que depende del sistema operativo: unidades, carpetas conocidas, papelera, abrir archivos |
| `crates/ai` | Integración opcional con Claude |
| `crates/plugins` | Plugins WebAssembly con permisos |
| `crates/app` | Aplicación Tauri: comandos, ventanas y miniaturas. La interfaz en TypeScript y SolidJS está en `crates/app/ui` |

Las decisiones de diseño y la justificación de cada dependencia están en [docs/DECISIONES.md](docs/DECISIONES.md), y las mediciones de rendimiento en [docs/RENDIMIENTO.md](docs/RENDIMIENTO.md).

## Contribuir

Las ideas, los reportes de errores y los pull requests son bienvenidos.

- Para un error, abre un [issue](../../issues) con los pasos para reproducirlo y, si puedes, el registro de diagnóstico.
- Los commits siguen [Conventional Commits](https://www.conventionalcommits.org/es/) en español, por ejemplo `feat: vista de columnas` o `fix: orden de fechas`.
- El código de producción no usa `unwrap()` ni `expect()`, y cada dependencia nueva se justifica en `docs/DECISIONES.md`.
- Ninguna operación destructiva sin papelera o respaldo y sin poder deshacerla.

¿Quieres extender Hialo sin tocar su código? Escribe un plugin: [docs/PLUGINS.md](docs/PLUGINS.md) explica cómo, con un ejemplo en `ejemplos/plugin-palabras`.

## Versiones

Cada etiqueta `vX.Y.Z` publica automáticamente una [Release](../../releases) con el instalador para Windows. La versión del programa y de los instaladores se toma de la etiqueta, así que siempre coinciden.

## Licencia

Hialo se distribuye con la [licencia MIT](LICENSE).
