# Decisiones de arquitectura

Registro de las decisiones importantes de Hialo y su motivo. Cada entrada nueva va al final.
El plan completo (fases, metas y cronograma) está en el documento «Plan maestro de Hialo».

## D-001 · Interfaz en Tauri 2 + TypeScript (13-dic-2026)

**Decisión:** la interfaz sigue en Tauri 2 con TypeScript, en lugar de una UI nativa en Rust (GPUI, iced, Slint, egui).

**Motivo:** el autor conoce bien TypeScript y la v0.2 ya tiene una UI funcional (pestañas, vista dividida, arrastre, filtros). Todo el trabajo pesado está en Rust; la UI solo pinta una lista virtualizada.

**Consecuencia:** el arranque en frío (< 300 ms) es el mayor riesgo, por WebView2. Se mide desde la fase 1 y se mitiga pintando primero desde caché.

## D-002 · SolidJS para la interfaz desde la fase 1 (13-dic-2026)

**Decisión:** la UI migra por partes de TypeScript sin framework a SolidJS.

**Motivo:** reactividad fina sin DOM virtual (unos 7 KB), ideal para listas grandes, y hace mantenible lo que viene (paleta de comandos, vista previa, panel de IA, ajustes). Sigue siendo TypeScript.

## D-003 · Workspace con seis crates (13-dic-2026)

**Decisión:** `core`, `indexer`, `platform`, `ai`, `plugins` y `app`. Solo `app` depende de Tauri.

**Motivo:** el núcleo se prueba y se mide sin abrir ventanas, y lo específico de Windows queda aislado detrás del trait `Sistema` para poder compilar y probar en Linux (CI) y portar a otros sistemas.

**Regla:** `core` e `indexer` no dependen de nada de interfaz. `ai` y `plugins` no tocan el disco directamente: proponen y el usuario aprueba.

## D-004 · Índice sin permisos de administrador por defecto (13-dic-2026)

**Decisión:** el índice de la fase 2 usará `jwalk` para el primer escaneo y `notify` para los cambios. Leer el diario USN / la MFT de NTFS será una opción activable.

**Motivo:** USN/MFT es lo más rápido pero exige ejecutar como administrador. La mayoría de usuarios no debería necesitarlo.

## D-005 · Errores con `thiserror` (13-dic-2026)

**Motivo:** las crates de librería exponen errores con tipo (`hialo_core::Error`) para poder distinguirlos en pruebas y en la UI. Los mensajes ya están en español y la app los pasa a texto en la frontera con la interfaz. `anyhow` solo se añadirá si la app llega a necesitar encadenar contexto.

**Regla:** sin `unwrap()` ni `expect()` en código de producción. Se hace cumplir con `clippy::unwrap_used` y `clippy::expect_used` en `deny` (en pruebas están permitidos, ver `clippy.toml`).

## D-006 · `parking_lot` para cerrojos (13-dic-2026)

**Motivo:** `std::sync::Mutex` devuelve `Result` por el «envenenamiento» tras un pánico, lo que obligaba a usar `unwrap()`. Con `panic = "abort"` en release ese caso no ocurre, y `parking_lot` además es más rápido y ligero. Es una de las crates más usadas del ecosistema.

## D-007 · Registro con `tracing` (13-dic-2026)

**Motivo:** estándar de facto, con niveles, campos estructurados y medición de tiempos (útil para las metas de rendimiento). Se escribe en `registros/hialo.log` dentro de la carpeta de datos local; el nivel se elige en la configuración o con `HIALO_LOG`. Nunca se registran contenidos de archivos ni claves.

## D-008 · Configuración en TOML (13-dic-2026)

**Motivo:** legible y editable a mano. Se usa `directories` para la ruta estándar de cada sistema (`%APPDATA%` en Windows). Se guarda de forma atómica (temporal + renombrar) y un archivo dañado se conserva como `config.toml.danado` en lugar de sobrescribirse.

## D-009 · Validación de nombres (13-dic-2026)

**Decisión:** todo nombre nuevo (renombrar, crear carpeta) pasa por `operaciones::validar_nombre`: rechaza `.`, `..`, separadores, caracteres que Windows no admite, nombres reservados (`CON`, `NUL`, `COM1`…), espacios o puntos finales y más de 255 bytes.

**Motivo:** evita *path traversal* y errores raros de Windows; también se aplicará a reglas y plugins.

## Dependencias y su justificación

| Crate | Para qué | Dónde |
| --- | --- | --- |
| serde, serde_json | serializar datos hacia la UI y la configuración | todas |
| thiserror | errores con tipo (D-005) | core, platform |
| tracing, tracing-subscriber | registro de diagnóstico | todas / app |
| parking_lot | cerrojos sin envenenamiento (D-006) | core, indexer |
| rayon | paralelismo de CPU: leer carpetas, ordenar, sumar tamaños | core, app |
| jwalk | recorrido de carpetas en paralelo para la búsqueda | indexer |
| toml, directories | configuración y rutas estándar (D-008) | core |
| trash | papelera del sistema: nunca se borra de forma definitiva | platform |
| sysinfo (solo discos) | unidades y espacio libre | platform |
| dirs | carpetas conocidas del usuario | platform |
| open | abrir con la aplicación predeterminada sin construir comandos de shell | platform |
| image (sin funciones por defecto) | miniaturas | app |
| percent-encoding | rutas en las URL del protocolo `miniatura://` | app |
| tauri, tauri-build | ventana, IPC y empaquetado | app |
| notify | avisos del sistema cuando cambia una carpeta abierta (D-013) y actualización del índice (D-016) | indexer |
| rusqlite (bundled) | guardar el índice de nombres entre sesiones (D-016) | indexer |
| nucleo-matcher | puntuación difusa de nombres con posiciones para resaltar (D-016) | indexer |
| tantivy | índice invertido para buscar dentro de archivos (D-017) | indexer |
| pdf-extract | texto de PDF para el índice de contenido, aislado con `catch_unwind` (D-017) | indexer |
| rusqlite (en core) | base local de etiquetas, colecciones, espacios y reglas (D-022) | core |
| file-id | identificador estable de archivo (índice NTFS / inodo) para seguir archivos movidos (D-022) | core |
| blake3 | hash rápido y seguro para confirmar duplicados (D-024) | core |
| regex | buscar y reemplazar con expresiones en el renombrado masivo, con límite de tamaño (D-025) | core |
| pulldown-cmark | Markdown a HTML para la vista previa, sin HTML crudo (D-019) | app |
| syntect (sin oniguruma) | resaltado de sintaxis en Rust con el paquete de lenguajes de Sublime (D-019) | app |
| git2 (sin `https` ni `ssh`) | estado, rama y diff leyendo el repositorio local con libgit2; sin red ni OpenSSL (D-026) | core |
| portable-pty | pseudoterminal multiplataforma (ConPTY en Windows) para la terminal integrada (D-027) | app |
| sysinfo (función `system`) | saber si la terminal tiene un programa en marcha antes de escribir en ella (D-027) | platform |
| @xterm/xterm, @xterm/addon-fit | emulador de terminal en la interfaz, cargado solo al abrir la terminal (D-027) | app/ui |
| chacha20poly1305 | cifrado autenticado XChaCha20-Poly1305 de RustCrypto (auditado por NCC Group) para la bóveda (D-031) | core |
| aead-stream | cifrado por bloques STREAM (Hoang, Reyhanitabar, Rogaway, Vizár) para archivos grandes sin cargarlos en memoria (D-031) | core |
| argon2 | derivar la clave de la contraseña con Argon2id, ganador de la Password Hashing Competition (D-031) | core |
| zeroize | borrar de la memoria claves y contraseñas en cuanto dejan de usarse (D-031) | core, app |
| getrandom | aleatoriedad del sistema operativo para sales, claves y nonces (D-031) | core |
| serde_json (en core) | cabecera e índice de la bóveda y perfiles de sincronización (D-031, D-032) | core |
| wasmtime (sin funciones por defecto: `cranelift`, `runtime`, `std`) | ejecutar plugins WebAssembly aislados, con límites de memoria e instrucciones (D-035) | plugins |
| wat (solo pruebas) | escribir módulos de prueba en texto para las pruebas del motor de plugins (D-035) | plugins (dev) |
| keyring-core + windows-native / apple-native / zbus-secret-service-keyring-store | guardar la clave de API en el Administrador de credenciales de Windows, el Llavero de macOS o Secret Service en Linux; el sucesor de `keyring` 3, dividido por sistema (D-036) | ai |
| ureq (`rustls`, `platform-verifier`, `json`) | cliente HTTP síncrono y pequeño para la API de Claude; valida certificados con el almacén del sistema (D-037) | ai |
| thiserror, parking_lot, zeroize (en ai) | errores con mensaje para la interfaz, el registro de gasto y borrar la clave de la memoria (D-036, D-038) | ai |
| solid-js, vite-plugin-solid | componentes reactivos de la interfaz (D-002, D-014) | app/ui |
| tempfile, proptest, criterion | carpetas temporales, pruebas por propiedades, benchmarks | dev |

## D-010 · Historial de deshacer en Rust, sin borrados definitivos (fase 1)

**Decisión:** cada operación se anota como una `Accion` con lo que realmente hizo (pares origen → destino). Deshacer una copia la envía a la papelera; deshacer una eliminación la restaura desde la papelera del sistema (`trash::os_limited`, disponible en Windows y Linux).

**Motivo:** cumplir la regla de «nunca una operación destructiva sin papelera y sin poder deshacer». Se prueba con `proptest`: cualquier secuencia de copiar, mover, renombrar, crear y eliminar se deshace por completo y se rehace igual.

## D-011 · Cola de operaciones con un hilo por tarea (fase 1)

**Motivo:** copiar o mover varias cosas a la vez es lo que hace el Explorador, y un hilo por tarea es simple. Los archivos de más de 4 MB se copian por bloques de 1 MB para poder pausar y cancelar a mitad; los pequeños usan la copia del sistema (más rápida y conserva atributos). Si se cancela, lo ya hecho queda en el historial y se puede deshacer.

## D-012 · Adelanto de carpetas grandes (fase 1)

**Decisión:** si una carpeta no está en caché, Rust lee las primeras 2.000 entradas, las ordena y las envía por un `tauri::ipc::Channel` antes de terminar de leer el resto.

**Motivo:** la meta es pintar algo en < 100 ms con 100.000 archivos. Ordenar todo exige leerlo todo; el adelanto llena la pantalla mientras tanto (medido: 22 ms).

## D-013 · Vigilancia con `notify` solo de las carpetas abiertas (fase 1)

**Motivo:** refrescar cuando otra app cambia algo sin vigilar el disco entero. Se vigila sin recursión la carpeta que muestra cada panel y los eventos se agrupan 250 ms. El índice de la fase 2 usará la vigilancia recursiva.

## D-014 · Migración a SolidJS por componentes (fase 1)

**Decisión:** los componentes nuevos se escriben en SolidJS (el primero: el panel de tareas). La lista virtual y el panel siguen en TypeScript sin framework hasta la fase 3, donde se rehace la vista con la galería y la vista previa.

**Motivo:** la lista virtual ya cumple las metas y reescribirla ahora no aporta; así la migración no frena funciones nuevas.

## D-015 · Agrupar en la interfaz (fase 1)

**Motivo:** agrupar por fecha necesita la zona horaria local («hoy», «esta semana»), que conoce el navegador. Se hace con un orden estable sobre la lista ya ordenada por Rust, así dentro de cada grupo se respeta el orden elegido. Cuesta unos milisegundos incluso con 100.000 entradas.

## D-016 · Índice de nombres en memoria con copia en SQLite (fase 2)

Las rutas se guardan como tabla de carpetas + entradas (nombre y carpeta padre), así un millón de archivos ocupa poco.
La búsqueda difusa usa `nucleo-matcher` en paralelo con Rayon y devuelve las posiciones de las letras para resaltarlas.
SQLite solo guarda una copia para arrancar rápido; al abrir se vuelve a escanear en segundo plano y `notify` (recursivo)
mantiene el índice al día. Por defecto se excluyen `node_modules`, `target`, `.git`, cachés y carpetas del sistema.
Si una búsqueda cae fuera de las raíces indexadas se usa el recorrido con jwalk de la fase 0. USN/MFT queda como opción futura.

## D-017 · Búsqueda en contenido con tantivy (fase 2)

Activada por defecto y se puede apagar en la configuración (`indice.contenido`). Indexa texto, código, Markdown y PDF de hasta 10 MB en un hilo
de baja prioridad. `pdf-extract` puede entrar en pánico con PDF dañados, por eso se llama dentro de `catch_unwind` y el perfil
de release pasa a `panic = "unwind"`: un PDF roto no puede cerrar la aplicación.

## D-018 · Paleta de comandos en SolidJS (fase 2)

Ctrl+K (o Ctrl+Shift+P) abre una paleta con tres secciones: acciones, lugares (lateral y recientes) y archivos del índice.
El filtro de acciones y lugares es difuso en la interfaz; los archivos se piden a Rust (`buscar_indice`). Cada acción es una
función ya existente, así la paleta no duplica lógica.

## D-019 · Vista previa generada en Rust y sin HTML del archivo (fase 3)

Markdown (`pulldown-cmark`) y código (`syntect` con `regex-fancy`, sin dependencias en C) se convierten a HTML en Rust.
El HTML que trae un archivo se muestra como texto, los enlaces solo admiten `http`, `https`, `mailto` y anclas, y las
imágenes remotas se convierten en enlaces (cargarlas avisaría a un tercero de que se abrió el archivo). La interfaz inserta
ese HTML ya saneado. Se leen como mucho 256 KB y se resalta hasta 128 KB. PDF, audio y video usan el visor de WebView2 y las
etiquetas `<audio>`/`<video>` con el protocolo `asset://`: no se añade pdf.js ni reproductores.

## D-020 · Galería como tercera vista de la lista virtual (fase 3)

La galería reutiliza `ListaVirtual` con celdas más grandes y siempre con miniaturas, que ya se generan en Rust y se guardan
en disco. No hay una segunda implementación de la cuadrícula.

## D-021 · Mapa de uso de disco con árbol compacto (fase 3)

`hialo_core::uso` recorre la carpeta en paralelo y guarda todas las subcarpetas pero solo los 48 archivos más grandes de cada
una; el resto se suma. Así explorar el mapa (entrar, subir) no vuelve a leer el disco y la memoria no crece con el número de
archivos. A la interfaz se manda una vista podada de dos niveles (máximo 150 y 60 elementos, «Otros» para lo menor al 0,05 %)
y el diseño «squarified» se calcula en TypeScript. Enviar a la papelera desde el mapa usa la cola normal: se puede deshacer.

## D-022 · Etiquetas y colecciones en SQLite con identificador estable (fase 4)

Etiquetas y colecciones son la misma tabla (`marcas`) con distinta clase: un archivo puede estar en varias sin duplicarse.
Se guarda la ruta y el identificador estable del archivo (`file-id`). La cola avisa de cada movimiento (mover, renombrar,
deshacer, rehacer) y las rutas se actualizan en el momento, también las de todo lo que haya dentro de una carpeta movida.
Si otro programa movió un archivo, al arrancar se busca su nombre en el índice y se confirma por el identificador. Los
colores solo admiten `#rgb` o `#rrggbb` porque terminan en el CSS. Las colecciones se abren como carpeta virtual
(`marca:<id>`) con el nuevo origen de listado `Rutas`.

## D-023 · Reglas: simular antes de aplicar y solo por la cola (fase 4)

Las rutas de una regla deben ser absolutas y sin `..`; el destino no puede ser la misma carpeta. Simular no toca nada. Al
aplicar se vuelve a simular en Rust y solo se hace lo que el usuario confirmó y sigue cumpliendo la regla. Mover, copiar y
papelera van por la cola normal: tienen progreso y se deshacen con Ctrl+Z. Una regla solo se puede marcar como automática
después de verla simulada; las automáticas vigilan su carpeta (sin subcarpetas), esperan 3 s a que los archivos dejen de
cambiar e ignoran descargas a medias (`.crdownload`, `.part`, `.tmp`).

## D-024 · Duplicados en tres pasadas con BLAKE3 (fase 4)

Tamaño → hash de los primeros 64 KB → hash completo, en paralelo y cancelable; solo se lee entero lo que coincide en todo lo
anterior. Los enlaces duros no cuentan como duplicados. Antes de enviar a la papelera se vuelve a comprobar que cada copia
sigue siendo idéntica a la que se conserva; si algo cambió, no se borra nada de ese grupo.

## D-025 · Renombrado masivo en dos fases (fase 4)

Primero todo pasa a nombres temporales y luego a los finales, así funcionan intercambios como a↔b. Si un paso falla se
deshacen los anteriores. Rust vuelve a calcular los nombres al aplicar (no se fía de la vista previa) y rechaza el lote si hay
nombres inválidos, repetidos o que chocan con archivos existentes. Todo queda como una sola acción de deshacer.

## D-026 · Git con libgit2 y solo lectura (fase 5)

Se eligió `git2` frente a `gix` porque su `status` y su diff son maduros y estables; se compila sin `https` ni `ssh`, así que
no hay OpenSSL ni acceso a red. Hialo solo lee: rama, commits por subir o bajar, el cambio de cada hijo de la carpeta (una
carpeta toma el más importante de su contenido; lo ignorado dentro de una carpeta con seguimiento no la marca como ignorada)
y el diff de un archivo frente a HEAD. Las rutas se pasan como pathspec literal para que `*` o `[` no se interpreten. No se
ejecuta el programa `git`.

## D-027 · Terminal integrada que sigue la carpeta sin escribir a ciegas (fase 5)

`portable-pty` abre el intérprete configurado (por defecto PowerShell 7, Windows PowerShell o cmd; en Linux/macOS `$SHELL`)
y la salida llega en bruto a xterm.js por un canal binario de Tauri. Para seguir la carpeta del panel, Rust escribe el cambio
de directorio solo si el intérprete no tiene procesos hijos (no hay un programa en marcha) y cita la ruta según el
intérprete: comillas simples dobladas en PowerShell (también las tipográficas), `'\''` en sh/bash/zsh y escapes en fish. En
cmd las comillas no impiden expandir `%VAR%` ni `!VAR!`, así que esas rutas no se siguen; tampoco ninguna con caracteres de
control. Si está ocupada, la interfaz lo indica y reintenta cuando el programa termina. Se puede desactivar.

## D-028 · Limpieza de proyectos solo de carpetas regenerables y a la papelera (fase 5)

Se detectan proyectos Node, Rust, Python, Java (Maven/Gradle), .NET, Flutter y Go por sus archivos de la raíz y solo se
proponen carpetas que su herramienta vuelve a generar, directamente bajo la raíz y sin enlaces. Las ambiguas exigen señales:
`target` de Rust debe tener `CACHEDIR.TAG` o `.rustc_info.json`, el de Maven `classes` o `maven-status`, y un entorno
virtual `pyvenv.cfg` (además no se marca por defecto). `dist` nunca se propone porque puede ser código propio. Justo antes
de limpiar, Rust vuelve a comprobar cada carpeta; todo va por la cola a la papelera y se deshace con Ctrl+Z.

## D-029 · «Abrir en mi editor» sin intérprete de comandos (fase 5)

El editor se busca en el PATH (en Windows con PATHEXT, porque `code` es `code.cmd`) o se da su ruta completa. Los
argumentos son una lista y `{ruta}` se sustituye dentro de cada uno; nunca se unen en una cadena ni pasan por un shell (la
biblioteca estándar de Rust escapa los argumentos de los `.cmd` y rechaza los que no se pueden escapar). Por defecto se usa
el primero que se encuentre: VS Code, Cursor, VSCodium, Zed, Sublime Text, Notepad++, IntelliJ IDEA o el Bloc de notas.

## D-030 · Historial de versiones con almacén por contenido (fase 6)

Se activa por carpeta (desactivado por defecto). Un vigilante `notify` recursivo guarda cada archivo 2 s después de su último
cambio para no copiarlo a medio escribir; no se guarda nada si el tamaño y la fecha no cambiaron o si el BLAKE3 coincide con
la última versión. Cada contenido se guarda una sola vez en `datos/versiones/objetos/ab/<blake3>` (se copia a un temporal
mientras se calcula el hash y luego se renombra) y SQLite apunta a él, así que diez versiones iguales ocupan una. Se excluyen
`.git`, `node_modules`, `target`, entornos virtuales, temporales de Office, descargas a medias y las bóvedas. Cada 6 horas se
borran las versiones más antiguas que los días de la carpeta, pero siempre quedan las tres últimas de cada archivo. Restaurar
en su sitio guarda antes lo actual, así que nunca se pierde nada; también se puede restaurar como copia y recuperar archivos
borrados. Se eligió un almacén propio frente a VSS o al historial de archivos de Windows porque funciona en cualquier unidad
y sin permisos de administrador.

## D-031 · Bóveda cifrada sin criptografía propia (fase 6)

Una bóveda es una carpeta `Nombre.boveda` que se puede copiar o sincronizar como cualquier otra. Solo se usan bibliotecas
de RustCrypto: la contraseña pasa por Argon2id (64 MiB, 3 pasadas; parámetros guardados y acotados al abrir para que un
archivo manipulado no agote la memoria) y la clave resultante solo descifra una clave maestra aleatoria envuelta con
XChaCha20-Poly1305, así que cambiar la contraseña no recifra los archivos. Cada archivo se cifra en bloques de 64 KiB con
STREAM (XChaCha20-Poly1305, nonce aleatorio de 19 bytes por archivo y su identificador como dato asociado): detecta bloques
alterados, reordenados, truncados o archivos intercambiados. El índice con los nombres también va cifrado. Antes de anotar un
archivo se descifra entero y se compara su BLAKE3; solo entonces, si el usuario lo pide, el original va a la papelera y sus
versiones se borran del historial (si no, quedarían copias sin cifrar). Las claves viven en `Zeroizing`, la bóveda se
bloquea tras 10 minutos sin uso y la contraseña no se guarda en ningún sitio: **si se olvida, el contenido no se puede
recuperar**, y la interfaz lo hace aceptar al crearla. Extraer nunca sobrescribe y quitar va a una papelera interna.

## D-032 · Sincronización en un sentido con respaldo en el destino (fase 6)

Perfiles de origen → destino (p. ej. un disco externo) guardados en SQLite. Primero se calcula un plan sin tocar nada
(nuevos, modificados por tamaño o por fecha con 2 s de margen por FAT/exFAT, y sobrantes si se pide espejo exacto) y el
usuario elige qué aplicar; al ejecutar se vuelve a planificar y solo se hace lo elegido que siga pendiente. Las unidades USB
no tienen papelera, así que lo que se reemplaza o se quita del destino se mueve a `destino/.hialo-sync/respaldo/<fecha>/` y
se borra a los 30 días. Cada copia va a un temporal y se renombra, para no dejar archivos a medias si se desconecta el disco.
No hay sincronización en dos sentidos: resolver conflictos sin perder datos queda fuera del alcance de esta fase.

## D-033 · Atajos configurables por identificador y modo Vim (fase 8)

Cada acción con atajo es un comando con un id estable, un grupo y sus teclas por defecto; el
manejador de teclado solo traduce la pulsación a «Ctrl+Alt+Shift+Tecla» y busca el comando. Las
letras se toman de `key` (respeta la distribución del teclado) y los símbolos de `code` (para que
Ctrl+\ o Ctrl+` funcionen en teclados en español). Lo personalizado se guarda aparte y solo como
diferencias, así una versión nueva puede añadir atajos sin pisar los del usuario. Al asignar una
tecla ya usada se le quita a la otra acción y se avisa. Esc, Intro, Tab y las flechas no se pueden
asignar. El modo Vim (desactivado por defecto) usa secuencias al estilo de Vim y ranger: `j/k`,
`h/l`, `gg/G`, `gt/gT`, `yy/dd/p`, `x` (a la papelera, con deshacer), `/` y `:`; muestra la
secuencia pendiente en una insignia y no interfiere con los campos de texto ni con la terminal.

## D-034 · Temas como datos validados (fase 8)

Un tema es JSON con base clara u oscura, acento, superficie, redondeo y, si se quiere, colores para
las siete variables de superficie y texto. Al importar solo se aceptan claves conocidas y colores
`#rgb`/`#rrggbb`, y se aplican con `style.setProperty` sobre variables CSS: un archivo de tema no
puede inyectar CSS ni HTML. El texto sobre el color de acento pasa a oscuro cuando el acento es claro
(luminancia relativa de WCAG), para que temas como «Alto contraste» sigan siendo legibles.

## D-035 · Plugins en WebAssembly sin funciones del sistema (fase 8)

Se eligió `wasmtime` (como decía el plan) frente a un lenguaje de scripts porque aísla por diseño:
un módulo WebAssembly solo puede tocar su propia memoria y lo que el anfitrión le dé. Hialo no le da
**nada**: ni WASI, ni funciones propias; un módulo con importaciones se rechaza al instalarlo. La
comunicación es JSON en memoria (`hialo_reservar` y `hialo_ejecutar`), así que el plugin no puede
leer otros archivos, salir a la red ni ejecutar programas. Lo que necesita llega en la entrada: los
metadatos de lo seleccionado y, solo con el permiso `leer_contenido` aprobado al instalarlo, su texto.
Lo que devuelve son propuestas: un mensaje, un texto plano o nombres nuevos (permiso `renombrar`),
que Rust valida (solo elementos que el plugin recibió, nombres sin separadores ni `..`) y que el
usuario revisa antes de aplicarlos en dos fases y con deshacer. Cada ejecución usa una instancia
nueva con 256 MiB de memoria, 1 MiB de pila y combustible (instrucciones) limitados, así un plugin
roto o malicioso no puede colgar la aplicación. Rendimiento: el módulo se compila una vez al
cargarlo con Cranelift y cada ejecución tarda microsegundos más el trabajo del plugin. La guía para
escribir plugins está en `docs/PLUGINS.md` y hay un ejemplo en `ejemplos/plugin-palabras`.

## D-036 · La clave de API en el almacén del sistema y nunca en la interfaz (fase 7)

La clave de Anthropic la guarda el usuario en Ajustes › IA y va directa al almacén seguro del sistema
(`keyring-core` con el almacén nativo: Administrador de credenciales en Windows, Llavero en macOS,
Secret Service en Linux). No se escribe en `config.toml`, en `ia.json` ni en el registro, y ningún
comando la devuelve a la interfaz: solo se puede guardar, borrar, probar o preguntar si existe. Al
leerla se envuelve en `Zeroizing` y se descarta tras la petición. «Probar» llama a `GET /v1/models`,
que no cuesta nada. Se usa la clave del usuario (y no un servidor intermedio de Hialo) para que nada
pase por terceros y el gasto quede en su propia cuenta.

## D-037 · Cliente HTTP propio de la API de mensajes (fase 7)

No hay SDK oficial de Anthropic para Rust, así que `hialo-ai` habla HTTP directamente con
`POST /v1/messages` (`anthropic-version: 2026-10-21`). Se eligió `ureq` en lugar de `reqwest` (lo que
decía el plan) porque las tareas ya corren en hilos de `spawn_blocking` y un cliente síncrono evita
arrastrar un segundo entorno asíncrono; usa rustls y valida con los certificados del sistema. Cada
petición usa `claude-opus-5-5` con un esfuerzo explícito (`medium` para preguntar y organizar, `low`
para nombres y resúmenes), razonamiento adaptativo (el modelo lo tiene siempre activo), salida
estructurada con esquema JSON cuando la tarea espera datos, y `fallbacks: "default"` (beta
`server-side-fallback-2026-07-01`): si los filtros de seguridad rechazan la petición, la API la repite
en el modelo de respaldo que recomienda Anthropic. Antes de leer la respuesta se mira `stop_reason`:
un rechazo o una respuesta cortada nunca se toman por válidas. En compilaciones de depuración,
`HIALO_IA_URL` permite probar contra un servidor local; en las versiones publicadas la URL es fija.

## D-038 · La IA prepara, enseña lo que envía y solo propone (fase 7)

Cada tarea se hace en dos pasos. `ia_preparar` comprueba que la IA está activada y que las rutas
están en una carpeta autorizada, y devuelve el texto exacto que saldría del equipo con su tamaño,
los tokens estimados y el coste máximo; `ia_enviar` solo envía lo que el usuario aprobó en esa vista.
Qué sale: para preguntar y organizar, el nombre de la carpeta (no su ruta completa) y, de cada
elemento hasta tres niveles, su ruta relativa, tamaño y fecha; nunca se entra en carpetas ocultas,
bóvedas ni `node_modules`, y no se siguen enlaces. Para proponer nombres, solo los nombres elegidos.
El contenido de un archivo solo sale al pedir «Resumir», y antes se comprueba que su ruta real
(resolviendo enlaces) sigue dentro de una carpeta autorizada. Las instrucciones a Claude dicen que
los nombres y el contenido son datos y no órdenes, pero la defensa real es que la respuesta se valida
contra lo enviado: Claude solo puede mover o renombrar elementos que vio, los destinos tienen que ser
rutas relativas dentro de la misma carpeta (sin `..` ni rutas absolutas) y se descartan choques y
movimientos de una carpeta dentro de sí misma. El plan aprobado se aplica por la cola normal: se crean
las carpetas que falten y se mueve por grupos, y Ctrl+Z lo deshace paso a paso. Hay un límite de gasto
mensual (5 US$ por defecto) que se comprueba antes de preparar y otra vez antes de enviar, con el peor
caso (entrada estimada más la salida máxima); después se anota lo que la API dice que se usó.

## D-039 · Selección con rectángulo calculada con la maqueta, no con el DOM

Arrastrar desde un espacio libre dibuja un rectángulo (`lazo.ts`) y selecciona lo que toca, como en el
Explorador de Windows. La lista es virtual y solo existen en el DOM las filas visibles, así que los
elementos tocados no se buscan por sus nodos: `ListaVirtual.enRectangulo` los calcula con la misma
maqueta que usa para pintar (filas, columnas y cabeceras de grupo). Así el rectángulo puede crecer con
el desplazamiento automático por miles de elementos sin pintarlos, y el coste depende de lo que abarca,
no del tamaño de la carpeta. En la vista de lista cada fila ocupa todo el ancho, de modo que el lazo
también empieza desde las columnas de fecha, tipo y tamaño o el hueco tras el nombre; arrastrar desde
el icono o el nombre sigue moviendo archivos. Sin teclas reemplaza la selección, con Shift la amplía y
con Ctrl invierte lo tocado; Esc la deja como estaba. La selección solo se vuelve a emitir cuando
cambia, para no recalcular la vista previa en cada movimiento.

## D-040 · Pool de hilos propio para el trabajo de disco en segundo plano

Calcular el tamaño de las carpetas de `C:\`, el mapa de uso, los duplicados y el escaneo del índice
recorren miles de carpetas durante minutos. Usaban el pool global de rayon, el mismo que usa el listado
para leer una carpeta, así que al entrar en `C:\` y luego en otra carpeta el listado esperaba a que se
liberaran hilos: la ventana parecía congelada (medido: 60 s para listar una carpeta de 6 elementos).
Ahora ese trabajo corre en un pool propio (`fondo.rs`, la mitad de los núcleos; el disco suele ser el
límite) y `jwalk` recorre en ese mismo pool. Además el listado de una carpeta pequeña (menos de 1024
entradas) ya no usa rayon, el cálculo de tamaños revisa la cancelación también dentro de carpetas
enormes, y la interfaz cancela el cálculo de la carpeta anterior en cuanto se navega a otra. Con todo
ello, listar mientras se calcula `C:\` tarda 1 ms.

## D-041 · Comprimir y extraer con `zip`, solo deflate y deflate64

Se usa el crate `zip` (el más usado en Rust para este formato, licencia MIT) sin sus funciones por
defecto: solo `deflate` con `zlib-rs` (Rust puro y rápido; ya estaba en el árbol), `deflate64` (el
Explorador de Windows lo usa al comprimir archivos grandes) y `time` para guardar las fechas. Se
dejan fuera bzip2, lzma, zstd, ppmd y el cifrado AES: casi ningún `.zip` los usa y cada uno añade
código y tiempo de compilación. Un `.zip` con uno de esos métodos da un error claro («formato no
admitido»). Se añade `time` con `local-offset` para escribir y leer las fechas en hora local, como el
Explorador. Las dos operaciones van por la cola (progreso, pausa, cancelación) y siguen la regla de no
destruir nada: escriben en un temporal oculto y solo al terminar le dan el nombre final, eligen un
nombre libre en vez de sobrescribir, y quedan en el historial como `Accion::Crear`, que al deshacer
manda lo creado a la papelera y al rehacer lo recupera. Al extraer se descartan las entradas con rutas
absolutas o con `..` (ataque «zip slip»), y lo que ya va comprimido (fotos, vídeo, otros archivos
comprimidos) se guarda sin volver a comprimirlo.

## D-042 · Actualizaciones propias desde las Releases de GitHub, comprobadas con SHA-256

Para actualizar sin ir a GitHub, Hialo consulta la API de releases (`/releases/latest`, que excluye
borradores y versiones de prueba) y compara la etiqueta con su versión con `semver`. Si hay una más
nueva, enseña las notas y, si el usuario acepta, descarga el instalador `…_x64-setup.exe` de esa
release, comprueba su SHA-256 contra la huella que GitHub publica para cada archivo (`digest`) y lo
ejecuta en modo pasivo (`/P /R`): solo muestra una barra de progreso, reemplaza los archivos y vuelve a
abrir Hialo. Se descartó `tauri-plugin-updater` porque exige una clave privada de firma guardada como
secreto del repositorio y un `latest.json` aparte; con la huella de GitHub no hay claves que custodiar
y sirve para las releases que ya existen. La protección es la de HTTPS con certificados del sistema
más la huella publicada: solo se aceptan descargas de `github.com/kevinJ1910/hialo/releases/download/`,
el archivo se guarda con un nombre propio en la carpeta temporal y, si el tamaño o la huella no
coinciden, se borra y no se ejecuta. La comprobación al arrancar (desactivable) espera unos segundos
para no competir con la primera carpeta, falla en silencio sin red y no vuelve a ofrecer una versión
que el usuario decidió omitir. Dependencias nuevas en la app: `ureq` (el mismo cliente HTTP que ya usa
`hialo-ai`), `sha2` y `semver` (ya estaban en el árbol).

## D-043 · Vista previa de Word y Excel leyendo su XML

Los `.docx` y `.xlsx` son un `.zip` con XML. Para previsualizarlos, Hialo lee `word/document.xml` (o el
libro, sus relaciones, los textos compartidos y cada hoja) con `quick-xml`, que ya estaba en el árbol de
dependencias, y genera su propio HTML: títulos, negrita, cursiva, listas y tablas en Word; una tabla
por hoja, con letras de columna y números de fila, en Excel. Todo el texto se escapa, como en el resto
de la vista previa, así que nada del archivo llega a la ventana como HTML. Cada parte se descomprime
hasta 24 MB como mucho y la vista se corta a 8 hojas, 300 filas y 40 columnas, para que un archivo
enorme o una bomba de compresión no bloqueen la app. Se descartó `calamine` porque solo resolvía Excel y
añadía más código del necesario; las fechas y los formatos numéricos de Excel se muestran como valores
sin formato.

## D-044 · El menú contextual de Windows a través de `Shell.Application`, sin `unsafe`

Propiedades, «Abrir con», el fondo de escritorio y las opciones que el sistema y los programas
instalados añaden al menú del Explorador viven en interfaces COM del shell. Llamarlas desde Rust exige
código `unsafe`, que el proyecto prohíbe, así que las ejecuta un PowerShell oculto
(`CREATE_NO_WINDOW`) con `Shell.Application`: `InvokeVerb` para las acciones estándar
(`properties`, `openas`, `runas`, `print`), `Verbs()` y `DoIt()` para «Más opciones de Windows…» y
`SystemParametersInfo` para el fondo. La ruta y la opción van en variables de entorno, nunca dentro
del script, así que un nombre de archivo no puede inyectar órdenes. Ventanas como Propiedades viven
dentro de ese proceso, que espera a que se cierren (como mucho una hora) buscando sus ventanas
visibles. Coste: lanzar PowerShell tarda unos cientos de milisegundos y listar las opciones de un
archivo, 1 o 2 segundos, por eso «Más opciones de Windows…» se carga solo al pedirlo.

La terminal también cambia: xterm.js recibe `windowsPty` (ConPTY y la compilación de Windows) para
no recolocar las líneas a la vez que ConPTY, que era lo que superponía el texto escrito; lo tecleado
se envía en orden y agrupado, y solo se redimensiona cuando el panel deja de cambiar de tamaño.
