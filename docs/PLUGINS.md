# Escribir un plugin para Hialo

Un plugin añade acciones al menú contextual. Corre como un módulo **WebAssembly aislado**: no puede
abrir archivos, usar la red, leer el reloj ni ejecutar programas, porque Hialo no le da ninguna
función del sistema (ni siquiera WASI). Todo lo que sabe llega en un JSON y todo lo que hace sale en
otro JSON que Hialo valida y muestra al usuario antes de aplicarlo.

Hay un ejemplo completo en [`ejemplos/plugin-palabras`](../ejemplos/plugin-palabras).

## Estructura

```
mi-plugin/
├─ hialo-plugin.toml   manifiesto
└─ plugin.wasm         módulo compilado (máx. 32 MiB)
```

Se instala desde **Ajustes › Plugins › Gestionar plugins…** (o la paleta, «Plugins…»): escribe la
carpeta, pulsa *Revisar* para ver qué permisos pide y luego *Instalar y activar*. Hialo copia los dos
archivos a su carpeta de datos; desinstalar envía esa copia a la papelera.

## Manifiesto

```toml
id = "palabras"                 # minúsculas, números y guiones
nombre = "Palabras y nombres"
version = "1.0.0"
descripcion = "Qué hace, en una frase."
autor = "Tu nombre"
permisos = ["leer_contenido", "renombrar"]   # opcional

[[acciones]]
id = "contar"
nombre = "Contar palabras"
extensiones = ["txt", "md"]     # vacío = cualquier archivo
carpetas = false                # true = también para carpetas
```

### Permisos

| Permiso | Qué permite |
| --- | --- |
| *(ninguno)* | Recibe ruta, nombre, extensión y tamaño de lo seleccionado. Puede devolver un mensaje o un texto. |
| `leer_contenido` | Además recibe el texto de cada archivo (UTF-8, hasta 1 MiB; los binarios y los grandes llegan sin texto). |
| `renombrar` | Puede proponer nombres nuevos **solo para los elementos que recibió**. El usuario los revisa y se aplican con deshacer (Ctrl+Z). |

## Interfaz del módulo

El módulo exporta:

- `memory`
- `hialo_reservar(tamano: i32) -> i32`: reserva memoria para la entrada y devuelve el puntero.
- `hialo_ejecutar(ptr: i32, tamano: i32) -> i64`: lee la entrada y devuelve `(ptr << 32) | tamano`
  de la salida.

Un módulo que **importe** cualquier función se rechaza al instalarlo.

Entrada:

```json
{
  "accion": "contar",
  "carpeta": "C:\\Users\\ana\\Documentos",
  "elementos": [
    { "ruta": "C:\\Users\\ana\\Documentos\\nota.txt", "nombre": "nota.txt", "extension": "txt", "tamano": 30, "es_dir": false, "texto": "hola…" }
  ]
}
```

Salida (todo opcional):

```json
{
  "mensaje": "Texto corto para el aviso (hasta 300 caracteres)",
  "texto": { "titulo": "Resultado", "contenido": "Texto plano que se muestra en una ventana" },
  "renombrar": [{ "ruta": "C:\\Users\\ana\\Documentos\\nota.txt", "nuevo": "nota-final.txt" }]
}
```

`nuevo` es solo un nombre: no puede llevar `\`, `/`, `..` ni nombres reservados de Windows. El texto
se muestra como texto plano, nunca como HTML.

## Límites

Cada ejecución usa una instancia nueva (el plugin no guarda estado entre llamadas) con 256 MiB de
memoria, 1 MiB de pila y un máximo de instrucciones; si se pasa, se detiene con «tardó demasiado».
La entrada se limita a 32 MiB y la salida a 4 MiB.

## Compilar en Rust

```sh
rustup target add wasm32-unknown-unknown
cd ejemplos/plugin-palabras
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/hialo_plugin_palabras.wasm plugin.wasm
```

Cualquier lenguaje que compile a WebAssembly sin importaciones sirve (C, Zig, AssemblyScript…).
