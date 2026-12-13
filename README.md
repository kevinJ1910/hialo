# Hialo

**Hialo** (del griego *hyalos*, vidrio) es un explorador de archivos para Windows hecho en **Rust** con **Tauri 2**: núcleo nativo rápido y una interfaz con estilo *liquid glass* (cristal translúcido, esquinas redondeadas, burbujas animadas) y mucha personalización.

## Características

- Ventana translúcida con **Mica / Acrylic / Tabbed** de Windows 11 (crate `window-vibrancy`) y cristal CSS con desenfoque.
- Barra lateral con accesos rápidos y unidades (con barra de uso).
- Navegación con atrás/adelante/subir, ruta clicable (breadcrumbs) y ruta editable (`Ctrl+L`).
- Vista de lista y de cuadrícula, orden por nombre/fecha/tamaño, mostrar ocultos.
- Abrir, copiar, cortar, pegar, renombrar (`F2`), nueva carpeta y eliminar (a la **papelera**).
- Búsqueda recursiva por nombre (`Ctrl+F`).
- **Pestañas** en la barra de título: `Ctrl+T` nueva, `Ctrl+W` cerrar, `Ctrl+Tab` siguiente, `Ctrl+1…9`, clic central en una carpeta para abrirla en otra pestaña. Se restauran al reabrir.
- **Arrastrar y soltar** archivos sobre carpetas, la barra lateral, la ruta o una pestaña (mantener el cursor encima la activa). Mueve por defecto; con `Ctrl` copia.
- **Vista previa**: miniaturas de imágenes en la cuadrícula, panel lateral (`Alt+P`) con imagen, dimensiones o el inicio de archivos de texto, y vista rápida a pantalla completa con `Espacio` (`←`/`→` para pasar imágenes).
- Selección múltiple (`Ctrl`/`Shift`/`Ctrl+A`) y menú contextual.
- Ajustes: tema oscuro/claro/auto, color de acento (paleta o personalizado), fondos, desenfoque, opacidad, redondeo, densidad, animaciones y burbujas. Se guardan automáticamente.

## Estructura

- `src-tauri/src/fs_ops.rs`: núcleo en Rust (listado, copia, mover, renombrar, búsqueda, papelera) con pruebas.
- `src-tauri/src/lib.rs`: comandos de Tauri y efecto de ventana.
- `ui/`: interfaz (HTML/CSS/JS sin dependencias ni paso de build).

## Ejecutar en Windows

Requisitos: [Rust](https://rustup.rs), WebView2 (incluido en Windows 11) y Visual Studio Build Tools (C++).

```powershell
cargo install tauri-cli --version "^2"
cargo tauri dev        # desarrollo
cargo tauri build      # instalador en target\release\bundle
```

El workflow `Compilar para Windows` también genera el instalador como artefacto en cada push.

## Pruebas

```bash
cargo test
```

> Arrastrar archivos desde otras aplicaciones hacia Hialo todavía no está soportado (el arrastre nativo de Tauri se desactivó para permitir el arrastre interno en WebView2).

> Nota: se desarrolló y probó en Linux (pruebas del núcleo y vista previa de la interfaz). Mica/Acrylic y la papelera de Windows no se han podido probar allí.
