# Rendimiento

Mediciones reales de las metas del plan. Se repiten al cerrar cada fase con `cargo bench`.
Equipo: entorno Linux de desarrollo (4 núcleos virtuales, sin GPU), sistema de archivos local.
En Windows con NTFS los tiempos de lectura de carpetas cambian; las mediciones en Windows se añadirán
con el benchmark de arranque en CI.

## Fase 1 (13-dic-2026)

| Meta | Medición | Resultado |
| --- | --- | --- |
| Primeros resultados de una carpeta con 100.000 archivos < 100 ms | `carpeta_100k/primer_lote_desde_disco` (criterion): tiempo hasta el adelanto de 2.000 entradas ya ordenadas | **21,8 ms** ✅ |
| (referencia) listado completo de 100.000 archivos desde disco | `carpeta_100k/listado_completo_desde_disco` | 159,7 ms, en segundo plano |
| (referencia) cambiar el orden de 100.000 entradas en caché | `carpeta_100k/reordenar_desde_cache` | 72,9 ms |
| Desplazamiento fluido | la lista virtual mantiene unas 24–40 filas en el DOM con 100.000 elementos | ✅ (medición de FPS pendiente para la fase 3) |
| Arranque en frío < 300 ms | pendiente de medir en Windows | — |

En la app real (compilación de depuración, Linux) el registro muestra `adelanto ms=33 n=2000` y
`listado ms=752 n=100000` para una carpeta personal con 100.000 archivos.

## Fase 2 (13-dic-2026)

| Meta | Medición | Resultado |
| --- | --- | --- |
| Buscar por nombre en 1.000.000 de archivos indexados < 50 ms | `indice_1m/<consulta>` (criterion), búsqueda difusa con límite de 200 | **22,9–28,5 ms** ✅ |

En la app real, buscar «contsep» encuentra `contrato_septiembre.pdf` con las letras resaltadas, y la búsqueda en contenido
de «presupuesto» devuelve el fragmento resaltado de un `.md`.

## Fase 3 (13-dic-2026)

| Medición | Resultado |
| --- | --- |
| `uso_100k/analizar`: mapa de uso de 100.000 archivos en 1.000 carpetas (caché del sistema caliente) | **39,4 ms** |
| `uso_100k/vista`: preparar la vista de dos niveles que recibe la interfaz | 0,22 ms |

Cómo repetirlo:

```
cargo bench -p hialo-core --bench listado
cargo bench -p hialo-indexer --bench busqueda
cargo bench -p hialo-core --bench uso
HIALO_LOG=debug npm run tauri dev   # tiempos de adelanto y listado en el registro
```
