//! Sistema de plugins de Hialo: módulos WebAssembly aislados con `wasmtime`.
//!
//! Un plugin es una carpeta con `hialo-plugin.toml` (manifiesto) y `plugin.wasm`. El módulo **no
//! recibe ninguna función del sistema**: ni archivos, ni red, ni reloj, ni WASI. Hialo le pasa un
//! JSON con los elementos seleccionados (y su texto solo si el manifiesto pide `leer_contenido` y el
//! usuario lo aprobó al instalarlo) y el plugin devuelve otro JSON con un mensaje, un texto para
//! mostrar o una propuesta de nombres nuevos, que el usuario revisa antes de aplicar.
//!
//! Cada ejecución usa una instancia nueva con límite de memoria, de pila y de «combustible»
//! (instrucciones), así un plugin con errores o malicioso no puede colgar Hialo ni guardar estado.
//!
//! ## Interfaz que exporta el módulo
//!
//! - `memory`: su memoria lineal.
//! - `hialo_reservar(tamano: i32) -> i32`: reserva `tamano` bytes y devuelve el puntero.
//! - `hialo_ejecutar(ptr: i32, tamano: i32) -> i64`: procesa la entrada (JSON UTF-8 en `ptr`) y
//!   devuelve `(ptr << 32) | tamano` de la salida, también JSON UTF-8.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use wasmtime::{Config, Engine, Instance, Module, Store, StoreLimits, StoreLimitsBuilder};

pub const MANIFIESTO: &str = "hialo-plugin.toml";
pub const MODULO: &str = "plugin.wasm";

/// Límites de cada ejecución.
const MEMORIA_MAX: usize = 256 * 1024 * 1024;
const COMBUSTIBLE: u64 = 4_000_000_000;
const ENTRADA_MAX: usize = 32 * 1024 * 1024;
const SALIDA_MAX: usize = 4 * 1024 * 1024;
const MODULO_MAX: u64 = 32 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("El plugin no es válido: {0}")]
    Invalido(String),
    #[error("El plugin falló: {0}")]
    Ejecucion(String),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

pub type Resultado<T> = Result<T, Error>;

/// Capacidades que un plugin puede pedir. El usuario las ve y las aprueba al instalarlo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permiso {
    /// Recibir el texto de los archivos seleccionados (hasta 1 MiB por archivo).
    LeerContenido,
    /// Proponer nombres nuevos para los elementos seleccionados.
    Renombrar,
}

/// Una acción que el plugin añade al menú contextual.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccionPlugin {
    pub id: String,
    pub nombre: String,
    /// Extensiones a las que se aplica (sin punto). Vacío = cualquier archivo.
    #[serde(default)]
    pub extensiones: Vec<String>,
    /// También se ofrece para carpetas.
    #[serde(default)]
    pub carpetas: bool,
}

/// Descripción de un plugin, leída de su `hialo-plugin.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifiesto {
    pub id: String,
    pub nombre: String,
    pub version: String,
    #[serde(default)]
    pub descripcion: String,
    #[serde(default)]
    pub autor: String,
    #[serde(default)]
    pub permisos: Vec<Permiso>,
    #[serde(default)]
    pub acciones: Vec<AccionPlugin>,
}

impl Manifiesto {
    pub fn leer(carpeta: &Path) -> Resultado<Self> {
        let texto =
            fs::read_to_string(carpeta.join(MANIFIESTO)).map_err(|e| Error::Invalido(format!("no se pudo leer {MANIFIESTO}: {e}")))?;
        let m: Manifiesto = toml::from_str(&texto).map_err(|e| Error::Invalido(e.to_string()))?;
        m.validar()?;
        Ok(m)
    }

    fn validar(&self) -> Resultado<()> {
        let id_valido =
            |s: &str| !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !id_valido(&self.id) {
            return Err(Error::Invalido("«id» solo puede tener minúsculas, números y guiones".into()));
        }
        if self.nombre.trim().is_empty() || self.nombre.len() > 80 {
            return Err(Error::Invalido("«nombre» debe tener entre 1 y 80 caracteres".into()));
        }
        if self.acciones.is_empty() || self.acciones.len() > 32 {
            return Err(Error::Invalido("debe declarar entre 1 y 32 acciones".into()));
        }
        for a in &self.acciones {
            if !id_valido(&a.id) || a.nombre.trim().is_empty() || a.nombre.len() > 80 {
                return Err(Error::Invalido(format!("acción «{}» con id o nombre no válidos", a.id)));
            }
        }
        Ok(())
    }

    pub fn tiene(&self, p: Permiso) -> bool {
        self.permisos.contains(&p)
    }
}

/// Lo que recibe el plugin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entrada {
    pub accion: String,
    pub carpeta: String,
    pub elementos: Vec<Elemento>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Elemento {
    pub ruta: String,
    pub nombre: String,
    pub extension: String,
    pub tamano: u64,
    pub es_dir: bool,
    /// Solo con el permiso `leer_contenido` y si el archivo es texto UTF-8 de hasta 1 MiB.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texto: Option<String>,
}

/// Lo que devuelve el plugin. Todo es opcional.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Salida {
    #[serde(default)]
    pub mensaje: Option<String>,
    #[serde(default)]
    pub texto: Option<TextoSalida>,
    #[serde(default)]
    pub renombrar: Vec<Cambio>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextoSalida {
    pub titulo: String,
    pub contenido: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cambio {
    pub ruta: String,
    pub nuevo: String,
}

/// Un plugin instalado y compilado.
#[derive(Debug)]
pub struct Plugin {
    pub manifiesto: Manifiesto,
    pub carpeta: PathBuf,
    modulo: Module,
}

impl Plugin {
    /// El mismo plugin ya compilado, pero leído desde otra carpeta (tras copiarlo al instalar).
    pub fn reubicar(self, carpeta: &Path) -> Self {
        Self { carpeta: carpeta.to_path_buf(), ..self }
    }
}

/// Motor compartido: compila módulos y ejecuta acciones.
#[derive(Debug, Clone)]
pub struct Motor {
    engine: Engine,
}

struct Estado {
    limites: StoreLimits,
}

impl Motor {
    pub fn new() -> Resultado<Self> {
        let mut c = Config::new();
        c.consume_fuel(true);
        c.max_wasm_stack(1024 * 1024);
        let engine = Engine::new(&c).map_err(|e| Error::Ejecucion(e.to_string()))?;
        Ok(Self { engine })
    }

    /// Lee y compila el plugin de `carpeta`, comprobando que no importa nada del sistema.
    pub fn cargar(&self, carpeta: &Path) -> Resultado<Plugin> {
        let manifiesto = Manifiesto::leer(carpeta)?;
        let ruta = carpeta.join(MODULO);
        let tam = fs::metadata(&ruta).map_err(|e| Error::Invalido(format!("falta {MODULO}: {e}")))?.len();
        if tam > MODULO_MAX {
            return Err(Error::Invalido(format!("{MODULO} ocupa más de 32 MiB")));
        }
        let bytes = fs::read(&ruta)?;
        let modulo = self.compilar(&bytes)?;
        Ok(Plugin { manifiesto, carpeta: carpeta.to_path_buf(), modulo })
    }

    pub fn compilar(&self, bytes: &[u8]) -> Resultado<Module> {
        let modulo = Module::new(&self.engine, bytes).map_err(|e| Error::Invalido(e.to_string()))?;
        if let Some(i) = modulo.imports().next() {
            return Err(Error::Invalido(format!("pide «{}::{}», pero los plugins no reciben funciones del sistema", i.module(), i.name())));
        }
        for (nombre, falta) in [("memory", "su memoria"), ("hialo_reservar", "hialo_reservar"), ("hialo_ejecutar", "hialo_ejecutar")] {
            if modulo.get_export(nombre).is_none() {
                return Err(Error::Invalido(format!("no exporta {falta}")));
            }
        }
        Ok(modulo)
    }

    /// Ejecuta una acción en una instancia nueva y con límites.
    pub fn ejecutar(&self, plugin: &Plugin, entrada: &Entrada) -> Resultado<Salida> {
        let json = serde_json::to_vec(entrada).map_err(|e| Error::Ejecucion(e.to_string()))?;
        let salida = self.ejecutar_bytes(&plugin.modulo, &json)?;
        serde_json::from_slice(&salida).map_err(|e| Error::Ejecucion(format!("respuesta no válida: {e}")))
    }

    fn ejecutar_bytes(&self, modulo: &Module, entrada: &[u8]) -> Resultado<Vec<u8>> {
        if entrada.len() > ENTRADA_MAX {
            return Err(Error::Ejecucion("demasiados datos para el plugin".into()));
        }
        let falla = |e: wasmtime::Error| match e.downcast_ref::<wasmtime::Trap>() {
            Some(wasmtime::Trap::OutOfFuel) => Error::Ejecucion("tardó demasiado y se detuvo".into()),
            Some(t) => Error::Ejecucion(t.to_string()),
            None => Error::Ejecucion(e.to_string()),
        };
        let limites = StoreLimitsBuilder::new().memory_size(MEMORIA_MAX).instances(1).tables(4).memories(1).build();
        let mut store = Store::new(&self.engine, Estado { limites });
        store.limiter(|e| &mut e.limites);
        store.set_fuel(COMBUSTIBLE).map_err(falla)?;
        let instancia = Instance::new(&mut store, modulo, &[]).map_err(falla)?;
        let memoria = instancia.get_memory(&mut store, "memory").ok_or_else(|| Error::Invalido("no exporta su memoria".into()))?;
        let reservar = instancia.get_typed_func::<i32, i32>(&mut store, "hialo_reservar").map_err(falla)?;
        let ejecutar = instancia.get_typed_func::<(i32, i32), i64>(&mut store, "hialo_ejecutar").map_err(falla)?;

        let largo = i32::try_from(entrada.len()).map_err(|_| Error::Ejecucion("entrada demasiado grande".into()))?;
        let ptr = reservar.call(&mut store, largo).map_err(falla)?;
        let ptr_u = usize::try_from(ptr).map_err(|_| Error::Ejecucion("puntero no válido".into()))?;
        memoria.write(&mut store, ptr_u, entrada).map_err(|_| Error::Ejecucion("puntero de entrada fuera de la memoria".into()))?;
        let r = ejecutar.call(&mut store, (ptr, largo)).map_err(falla)? as u64;
        let (sptr, slen) = ((r >> 32) as usize, (r & 0xffff_ffff) as usize);
        if slen > SALIDA_MAX {
            return Err(Error::Ejecucion("la respuesta supera 4 MiB".into()));
        }
        let mut salida = vec![0; slen];
        memoria.read(&store, sptr, &mut salida).map_err(|_| Error::Ejecucion("respuesta fuera de la memoria".into()))?;
        Ok(salida)
    }
}

/// Las acciones de `plugin` que aplican a una selección (todas sus extensiones deben encajar).
pub fn acciones_para<'a>(plugin: &'a Manifiesto, elementos: &[(String, bool)]) -> Vec<&'a AccionPlugin> {
    plugin
        .acciones
        .iter()
        .filter(|a| {
            !elementos.is_empty()
                && elementos.iter().all(|(ext, es_dir)| {
                    if *es_dir {
                        a.carpetas
                    } else {
                        a.extensiones.is_empty() || a.extensiones.iter().any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(ext))
                    }
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plugin mínimo en WAT: devuelve siempre `{"mensaje":"hola"}`.
    const HOLA: &str = r#"
      (module
        (memory (export "memory") 1)
        (data (i32.const 0) "{\"mensaje\":\"hola\"}")
        (func (export "hialo_reservar") (param i32) (result i32) (i32.const 1024))
        (func (export "hialo_ejecutar") (param i32 i32) (result i64)
          (i64.const 18)))
    "#;

    fn motor() -> Motor {
        Motor::new().unwrap()
    }

    fn ejecutar(wat: &str) -> Resultado<Vec<u8>> {
        let m = motor();
        let modulo = m.compilar(&wat::parse_str(wat).unwrap())?;
        m.ejecutar_bytes(&modulo, br#"{"accion":"a","carpeta":"/","elementos":[]}"#)
    }

    #[test]
    fn ejecuta_y_devuelve_json() {
        let s: Salida = serde_json::from_slice(&ejecutar(HOLA).unwrap()).unwrap();
        assert_eq!(s.mensaje.as_deref(), Some("hola"));
    }

    #[test]
    fn rechaza_importaciones() {
        let wat = r#"(module (import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))
          (memory (export "memory") 1)
          (func (export "hialo_reservar") (param i32) (result i32) (i32.const 0))
          (func (export "hialo_ejecutar") (param i32 i32) (result i64) (i64.const 0)))"#;
        let e = ejecutar(wat).unwrap_err().to_string();
        assert!(e.contains("fd_write"), "{e}");
    }

    #[test]
    fn corta_bucles_infinitos() {
        let wat = r#"(module (memory (export "memory") 1)
          (func (export "hialo_reservar") (param i32) (result i32) (i32.const 0))
          (func (export "hialo_ejecutar") (param i32 i32) (result i64) (loop $l (br $l)) (i64.const 0)))"#;
        let e = ejecutar(wat).unwrap_err().to_string();
        assert!(e.contains("tardó demasiado"), "{e}");
    }

    #[test]
    fn limita_la_memoria() {
        // Intenta crecer a 8 GiB (131072 páginas): el límite lo impide y memory.grow devuelve -1.
        let wat = r#"(module (memory (export "memory") 1)
          (func (export "hialo_reservar") (param i32) (result i32) (i32.const 0))
          (func (export "hialo_ejecutar") (param i32 i32) (result i64)
            (if (i32.eq (memory.grow (i32.const 131071)) (i32.const -1)) (then unreachable))
            (i64.const 0)))"#;
        assert!(ejecutar(wat).is_err());
    }

    #[test]
    fn salida_fuera_de_memoria() {
        let wat = r#"(module (memory (export "memory") 1)
          (func (export "hialo_reservar") (param i32) (result i32) (i32.const 0))
          (func (export "hialo_ejecutar") (param i32 i32) (result i64) (i64.const 0x0000ffff00000100)))"#;
        assert!(ejecutar(wat).unwrap_err().to_string().contains("fuera de la memoria"));
    }

    #[test]
    fn manifiesto_y_acciones() {
        let d = tempfile::tempdir().unwrap();
        fs::write(
            d.path().join(MANIFIESTO),
            r#"id = "palabras"
nombre = "Contar palabras"
version = "1.0.0"
permisos = ["leer_contenido"]
[[acciones]]
id = "contar"
nombre = "Contar palabras"
extensiones = ["txt", "md"]
"#,
        )
        .unwrap();
        let m = Manifiesto::leer(d.path()).unwrap();
        assert!(m.tiene(Permiso::LeerContenido) && !m.tiene(Permiso::Renombrar));
        assert_eq!(acciones_para(&m, &[("TXT".into(), false), ("md".into(), false)]).len(), 1);
        assert!(acciones_para(&m, &[("txt".into(), false), ("pdf".into(), false)]).is_empty());
        assert!(acciones_para(&m, &[("".into(), true)]).is_empty());

        fs::write(
            d.path().join(MANIFIESTO),
            "id = \"../malo\"\nnombre = \"x\"\nversion = \"1\"\n[[acciones]]\nid = \"a\"\nnombre = \"a\"\n",
        )
        .unwrap();
        assert!(Manifiesto::leer(d.path()).is_err());
    }
}
