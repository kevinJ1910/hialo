//! Detección de proyectos de programación y de las carpetas que se pueden regenerar
//! (dependencias descargadas, compilaciones y cachés) para liberar espacio.
//!
//! Solo se proponen carpetas que están directamente dentro de la raíz del proyecto, que no son
//! enlaces y que tienen las señales propias de su herramienta (por ejemplo `target` de Rust debe
//! contener `CACHEDIR.TAG` o `.rustc_info.json`). La limpieza la hace la cola de tareas enviando
//! a la papelera, así que se puede deshacer.

use crate::control::Control;
use crate::{tamanos, Resultado};
use rayon::prelude::*;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

/// Profundidad máxima a la que se buscan proyectos bajo la carpeta elegida.
const PROFUNDIDAD: usize = 8;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Tipo {
    Node,
    Rust,
    Python,
    Java,
    DotNet,
    Flutter,
    Go,
}

/// Carpeta regenerable dentro de un proyecto.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Limpiable {
    pub ruta: String,
    pub nombre: String,
    pub tamano: u64,
    /// Se marca por defecto. Los entornos virtuales de Python no, porque recrearlos cuesta más.
    pub recomendado: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Proyecto {
    pub ruta: String,
    pub nombre: String,
    pub tipos: Vec<Tipo>,
    pub limpiables: Vec<Limpiable>,
    /// Última modificación de los archivos de la raíz (milisegundos Unix): indica si sigue activo.
    pub modificado: u64,
}

impl Proyecto {
    pub fn recuperable(&self) -> u64 {
        self.limpiables.iter().map(|l| l.tamano).sum()
    }
}

#[derive(Debug, Default)]
pub struct Progreso {
    pub carpetas: AtomicU64,
    pub proyectos: AtomicU64,
}

/// Lo que hay en la raíz de una carpeta, leído una sola vez.
struct Raiz {
    archivos: Vec<String>,
    dirs: Vec<String>,
}

impl Raiz {
    fn leer(dir: &Path) -> Option<Self> {
        let mut r = Raiz { archivos: Vec::new(), dirs: Vec::new() };
        for e in fs::read_dir(dir).ok()?.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let Some(n) = e.file_name().to_str().map(str::to_string) else { continue };
            if ft.is_symlink() {
                continue;
            } else if ft.is_dir() {
                r.dirs.push(n);
            } else {
                r.archivos.push(n);
            }
        }
        Some(r)
    }
    fn archivo(&self, n: &str) -> bool {
        self.archivos.iter().any(|a| a == n)
    }
    fn con_extension(&self, ext: &[&str]) -> bool {
        self.archivos
            .iter()
            .any(|a| Path::new(a).extension().and_then(|e| e.to_str()).is_some_and(|e| ext.iter().any(|x| e.eq_ignore_ascii_case(x))))
    }
    fn dir(&self, n: &str) -> bool {
        self.dirs.iter().any(|d| d == n)
    }
}

fn tipos(r: &Raiz) -> Vec<Tipo> {
    let mut t = Vec::new();
    if r.archivo("package.json") {
        t.push(Tipo::Node);
    }
    if r.archivo("Cargo.toml") {
        t.push(Tipo::Rust);
    }
    if ["pyproject.toml", "requirements.txt", "setup.py", "setup.cfg", "Pipfile"].iter().any(|a| r.archivo(a)) {
        t.push(Tipo::Python);
    }
    if ["pom.xml", "build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts"].iter().any(|a| r.archivo(a)) {
        t.push(Tipo::Java);
    }
    if r.con_extension(&["csproj", "fsproj", "vbproj", "sln"]) {
        t.push(Tipo::DotNet);
    }
    if r.archivo("pubspec.yaml") {
        t.push(Tipo::Flutter);
    }
    if r.archivo("go.mod") {
        t.push(Tipo::Go);
    }
    t
}

/// Carpetas regenerables de la raíz `dir` según sus tipos. Sin tamaños todavía.
fn candidatos(dir: &Path, r: &Raiz, tipos: &[Tipo]) -> Vec<(String, bool)> {
    let tiene = |t: Tipo| tipos.contains(&t);
    let contiene = |sub: &str, señales: &[&str]| señales.iter().any(|s| dir.join(sub).join(s).exists());
    let mut c: Vec<(String, bool)> = Vec::new();
    let mut poner = |n: &str, recomendado: bool| {
        if r.dir(n) && !c.iter().any(|(x, _)| x == n) {
            c.push((n.to_string(), recomendado));
        }
    };
    if tiene(Tipo::Node) {
        for n in ["node_modules", ".next", ".nuxt", ".svelte-kit", ".turbo", ".parcel-cache", ".angular"] {
            poner(n, true);
        }
    }
    if tiene(Tipo::Rust) && contiene("target", &["CACHEDIR.TAG", ".rustc_info.json"]) {
        poner("target", true);
    }
    if tiene(Tipo::Python) {
        for n in ["__pycache__", ".pytest_cache", ".mypy_cache", ".ruff_cache", ".tox", ".nox"] {
            poner(n, true);
        }
        for n in [".venv", "venv", "env"] {
            if contiene(n, &["pyvenv.cfg"]) {
                poner(n, false);
            }
        }
    }
    if tiene(Tipo::Java) {
        if r.archivo("pom.xml") && contiene("target", &["classes", "maven-status", "maven-archiver"]) {
            poner("target", true);
        }
        if ["build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts"].iter().any(|a| r.archivo(a)) {
            poner(".gradle", true);
            poner("build", true);
        }
    }
    if tiene(Tipo::DotNet) {
        poner("bin", true);
        poner("obj", true);
    }
    if tiene(Tipo::Flutter) {
        poner(".dart_tool", true);
        poner("build", true);
    }
    c
}

fn modificado(dir: &Path, r: &Raiz) -> u64 {
    r.archivos
        .iter()
        .filter_map(|a| fs::metadata(dir.join(a)).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .max()
        .unwrap_or(0)
}

fn nombre(dir: &Path) -> String {
    dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| dir.display().to_string())
}

/// Detecta si `dir` es un proyecto. Calcula el tamaño de sus carpetas regenerables.
pub fn detectar(dir: &Path) -> Option<Proyecto> {
    let r = Raiz::leer(dir)?;
    let t = tipos(&r);
    if t.is_empty() {
        return None;
    }
    let mut p = Proyecto {
        ruta: dir.display().to_string(),
        nombre: nombre(dir),
        limpiables: Vec::new(),
        modificado: modificado(dir, &r),
        tipos: t,
    };
    p.limpiables = candidatos(dir, &r, &p.tipos)
        .into_iter()
        .map(|(n, recomendado)| Limpiable { ruta: dir.join(&n).display().to_string(), nombre: n, tamano: 0, recomendado })
        .collect();
    medir(&mut p.limpiables, &AtomicBool::new(false));
    Some(p)
}

fn medir(l: &mut [Limpiable], cancelar: &AtomicBool) {
    crate::fondo::instalar(|| l.par_iter_mut().for_each(|x| x.tamano = tamanos::calcular(Path::new(&x.ruta), cancelar).unwrap_or(0)));
}

/// Busca proyectos con algo que limpiar bajo `raiz` (incluida). No entra en carpetas ocultas ni
/// en las regenerables. Devuelve los proyectos ordenados por espacio recuperable.
pub fn buscar(raiz: &Path, control: &Control, progreso: &Progreso) -> Resultado<Vec<Proyecto>> {
    let mut hallados = Vec::new();
    let mut pila: Vec<(PathBuf, usize)> = vec![(raiz.to_path_buf(), 0)];
    while let Some((dir, prof)) = pila.pop() {
        control.punto()?;
        progreso.carpetas.fetch_add(1, Ordering::Relaxed);
        let Some(r) = Raiz::leer(&dir) else { continue };
        let t = tipos(&r);
        let mut saltar: Vec<String> = Vec::new();
        if !t.is_empty() {
            let c = candidatos(&dir, &r, &t);
            saltar = c.iter().map(|(n, _)| n.clone()).collect();
            if !c.is_empty() {
                progreso.proyectos.fetch_add(1, Ordering::Relaxed);
                hallados.push(Proyecto {
                    ruta: dir.display().to_string(),
                    nombre: nombre(&dir),
                    modificado: modificado(&dir, &r),
                    limpiables: c
                        .into_iter()
                        .map(|(n, recomendado)| Limpiable { ruta: dir.join(&n).display().to_string(), nombre: n, tamano: 0, recomendado })
                        .collect(),
                    tipos: t,
                });
            }
        }
        if prof >= PROFUNDIDAD {
            continue;
        }
        for d in &r.dirs {
            if d.starts_with('.')
                || saltar.contains(d)
                || matches!(d.as_str(), "node_modules" | "target" | "$RECYCLE.BIN" | "System Volume Information")
            {
                continue;
            }
            pila.push((dir.join(d), prof + 1));
        }
    }
    // Los tamaños se miden al final, todos en paralelo.
    let cancelar = AtomicBool::new(false);
    for p in &mut hallados {
        control.punto()?;
        medir(&mut p.limpiables, &cancelar);
    }
    for p in &mut hallados {
        p.limpiables.retain(|l| l.tamano > 0);
    }
    hallados.retain(|p| !p.limpiables.is_empty());
    hallados.sort_by_key(|p| std::cmp::Reverse(p.recuperable()));
    Ok(hallados)
}

/// Comprueba que `ruta` sigue siendo una carpeta regenerable de un proyecto (justo antes de
/// limpiar: entre la búsqueda y la confirmación pudo cambiar algo).
pub fn es_limpiable(ruta: &Path) -> bool {
    let (Some(padre), Some(n)) = (ruta.parent(), ruta.file_name().and_then(|n| n.to_str())) else { return false };
    let Ok(m) = fs::symlink_metadata(ruta) else { return false };
    if !m.is_dir() || m.file_type().is_symlink() {
        return false;
    }
    let Some(r) = Raiz::leer(padre) else { return false };
    let t = tipos(&r);
    candidatos(padre, &r, &t).iter().any(|(x, _)| x == n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crear(base: &Path, rel: &str, contenido: &[u8]) {
        let p = base.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, contenido).unwrap();
    }

    #[test]
    fn detecta_node_y_rust_con_sus_senales() {
        let d = tempfile::tempdir().unwrap();
        let b = d.path();
        crear(b, "web/package.json", b"{}");
        crear(b, "web/node_modules/x/index.js", &[0; 1000]);
        crear(b, "web/dist/app.js", b"x"); // `dist` puede ser código propio: no se toca.
        crear(b, "cli/Cargo.toml", b"");
        crear(b, "cli/target/CACHEDIR.TAG", b"tag");
        crear(b, "cli/target/debug/cli", &[0; 5000]);
        // Un `target` sin las señales de Cargo no es limpiable.
        crear(b, "raro/Cargo.toml", b"");
        crear(b, "raro/target/importante.txt", b"no borrar");

        let p = buscar(b, &Control::new(), &Progreso::default()).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].nombre, "cli");
        assert_eq!(p[0].tipos, vec![Tipo::Rust]);
        assert_eq!(p[0].limpiables[0].nombre, "target");
        assert!(p[0].recuperable() >= 5000);
        assert_eq!(p[1].limpiables.iter().map(|l| l.nombre.as_str()).collect::<Vec<_>>(), vec!["node_modules"]);

        assert!(es_limpiable(&b.join("web/node_modules")));
        assert!(!es_limpiable(&b.join("web/dist")));
        assert!(!es_limpiable(&b.join("raro/target")));
        assert!(!es_limpiable(&b.join("web/node_modules/x")));
    }

    #[test]
    fn entorno_virtual_no_recomendado_y_deteccion_directa() {
        let d = tempfile::tempdir().unwrap();
        let b = d.path();
        crear(b, "requirements.txt", b"requests");
        crear(b, ".venv/pyvenv.cfg", b"home = /usr");
        crear(b, "__pycache__/m.pyc", b"x");
        let p = detectar(b).unwrap();
        assert_eq!(p.tipos, vec![Tipo::Python]);
        let venv = p.limpiables.iter().find(|l| l.nombre == ".venv").unwrap();
        assert!(!venv.recomendado);
        assert!(p.limpiables.iter().any(|l| l.nombre == "__pycache__" && l.recomendado));
        assert!(detectar(&b.join("__pycache__")).is_none());
    }
}
