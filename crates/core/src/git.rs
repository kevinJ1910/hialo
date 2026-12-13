//! Integración con Git: rama actual, estado de cada elemento de una carpeta y diff rápido.
//!
//! Se usa libgit2 (crate `git2`) sin red ni SSH: solo se lee el repositorio local. Nada de esto
//! ejecuta comandos externos.

use crate::{Error, Resultado};
use git2::{BranchType, DiffFormat, DiffOptions, ErrorCode, Repository, Status, StatusOptions};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Límite del texto de un diff: lo que pasa de aquí se corta.
const MAX_DIFF: usize = 512 * 1024;

/// Cambio de un elemento respecto al último commit, de mayor a menor prioridad al resumir carpetas.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Cambio {
    Ignorado,
    SinSeguimiento,
    Renombrado,
    Eliminado,
    Nuevo,
    Modificado,
    Conflicto,
}

impl Cambio {
    fn de(s: Status) -> Option<Self> {
        Some(if s.is_conflicted() {
            Cambio::Conflicto
        } else if s.intersects(Status::WT_MODIFIED | Status::INDEX_MODIFIED | Status::WT_TYPECHANGE | Status::INDEX_TYPECHANGE) {
            Cambio::Modificado
        } else if s.contains(Status::INDEX_NEW) {
            Cambio::Nuevo
        } else if s.intersects(Status::WT_DELETED | Status::INDEX_DELETED) {
            Cambio::Eliminado
        } else if s.intersects(Status::WT_RENAMED | Status::INDEX_RENAMED) {
            Cambio::Renombrado
        } else if s.contains(Status::WT_NEW) {
            Cambio::SinSeguimiento
        } else if s.contains(Status::IGNORED) {
            Cambio::Ignorado
        } else {
            return None;
        })
    }
}

/// Estado Git de una carpeta.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct EstadoGit {
    /// Carpeta de trabajo del repositorio.
    pub raiz: String,
    /// Rama actual, o el commit abreviado si HEAD está separado.
    pub rama: String,
    pub separado: bool,
    /// Commits por delante y por detrás de la rama remota que sigue (si sigue alguna).
    pub adelante: usize,
    pub atras: usize,
    /// Cambio de cada hijo directo de la carpeta (nombre → cambio). Una carpeta toma el cambio más
    /// importante de su contenido.
    pub cambios: HashMap<String, Cambio>,
    /// Cambios en total dentro de la carpeta (sin contar ignorados).
    pub total: usize,
}

fn git(e: git2::Error) -> Error {
    Error::Git(e.message().to_string())
}

/// Ruta de `carpeta` relativa a la carpeta de trabajo, con `/` como separador. `None` si está fuera
/// (por ejemplo dentro de `.git`).
fn relativa(trabajo: &Path, carpeta: &Path) -> Option<String> {
    let t = fs::canonicalize(trabajo).ok()?;
    let c = fs::canonicalize(carpeta).ok()?;
    let rel = c.strip_prefix(&t).ok()?;
    let mut partes = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(p) => partes.push(p.to_str()?.to_string()),
            _ => return None,
        }
    }
    if partes.first().is_some_and(|p| p == ".git") {
        return None;
    }
    Some(partes.join("/"))
}

fn nombre_rama(repo: &Repository) -> (String, bool) {
    match repo.head() {
        Ok(h) if h.is_branch() => (h.shorthand().unwrap_or("HEAD").to_string(), false),
        Ok(h) => {
            let id = h.target().map(|o| o.to_string()).unwrap_or_default();
            (id.chars().take(7).collect(), true)
        }
        // Repositorio recién creado sin commits: HEAD apunta a una rama que aún no existe.
        Err(e) if e.code() == ErrorCode::UnbornBranch => {
            let rama = repo
                .find_reference("HEAD")
                .ok()
                .and_then(|r| r.symbolic_target().ok().flatten().map(|t| t.trim_start_matches("refs/heads/").to_string()))
                .unwrap_or_else(|| "main".into());
            (rama, false)
        }
        Err(_) => ("HEAD".into(), true),
    }
}

fn adelante_atras(repo: &Repository, rama: &str, separado: bool) -> (usize, usize) {
    if separado {
        return (0, 0);
    }
    let calc = || -> Option<(usize, usize)> {
        let local = repo.find_branch(rama, BranchType::Local).ok()?;
        let remota = local.upstream().ok()?;
        repo.graph_ahead_behind(local.get().target()?, remota.get().target()?).ok()
    };
    calc().unwrap_or((0, 0))
}

/// Estado Git de `carpeta`, o `None` si no está dentro de un repositorio con carpeta de trabajo.
pub fn estado(carpeta: &Path) -> Resultado<Option<EstadoGit>> {
    let repo = match Repository::discover(carpeta) {
        Ok(r) => r,
        Err(e) if e.code() == ErrorCode::NotFound => return Ok(None),
        Err(e) => return Err(git(e)),
    };
    let Some(trabajo) = repo.workdir().map(Path::to_path_buf) else { return Ok(None) };
    let (rama, separado) = nombre_rama(&repo);
    let (adelante, atras) = adelante_atras(&repo, &rama, separado);
    let mut cambios: HashMap<String, Cambio> = HashMap::new();
    let mut total = 0;
    if let Some(rel) = relativa(&trabajo, carpeta) {
        let prefijo = if rel.is_empty() { String::new() } else { format!("{rel}/") };
        let mut op = StatusOptions::new();
        op.include_untracked(true)
            .recurse_untracked_dirs(false)
            .include_ignored(true)
            .recurse_ignored_dirs(false)
            .exclude_submodules(true)
            .renames_head_to_index(true)
            // Coincidencia literal: nombres con «*» o «[» no se interpretan como patrones.
            .disable_pathspec_match(true);
        if !prefijo.is_empty() {
            op.pathspec(&prefijo);
        }
        let estados = repo.statuses(Some(&mut op)).map_err(git)?;
        for e in estados.iter() {
            let (Some(ruta), Some(c)) = (e.path().ok(), Cambio::de(e.status())) else { continue };
            let Some(resto) = ruta.strip_prefix(&prefijo) else { continue };
            let hijo = resto.split('/').next().unwrap_or(resto);
            if hijo.is_empty() {
                continue;
            }
            // Algo ignorado dentro de una carpeta (p. ej. `web/node_modules`) no hace ignorada a la carpeta.
            let directo = resto.len() == hijo.len() || resto.len() == hijo.len() + 1;
            if c == Cambio::Ignorado && !directo {
                continue;
            }
            if c != Cambio::Ignorado {
                total += 1;
            }
            let v = cambios.entry(hijo.to_string()).or_insert(c);
            // Una carpeta ignorada no hereda nada; una con cambios muestra el más importante.
            if c > *v {
                *v = c;
            }
        }
    }
    Ok(Some(EstadoGit { raiz: trabajo.to_string_lossy().into_owned(), rama, separado, adelante, atras, cambios, total }))
}

/// Diff de un archivo frente al último commit (índice y carpeta de trabajo juntos).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Diferencias {
    /// Diff unificado. Cada línea empieza por `+`, `-`, ` ` o es una cabecera.
    pub texto: String,
    pub agregadas: usize,
    pub quitadas: usize,
    pub binario: bool,
    pub truncado: bool,
}

/// Diff rápido de `archivo` dentro de su repositorio.
pub fn diferencias(archivo: &Path) -> Resultado<Diferencias> {
    let padre = archivo.parent().ok_or_else(|| Error::RutaInvalida(archivo.display().to_string()))?;
    let repo = Repository::discover(padre).map_err(git)?;
    let trabajo: PathBuf = repo.workdir().ok_or_else(|| Error::Git("repositorio sin carpeta de trabajo".into()))?.to_path_buf();
    let nombre = archivo.file_name().and_then(|n| n.to_str()).ok_or_else(|| Error::RutaInvalida(archivo.display().to_string()))?;
    let dir = relativa(&trabajo, padre).ok_or_else(|| Error::Git("el archivo no está en la carpeta de trabajo".into()))?;
    let rel = if dir.is_empty() { nombre.to_string() } else { format!("{dir}/{nombre}") };

    let arbol = match repo.head() {
        Ok(h) => Some(h.peel_to_tree().map_err(git)?),
        Err(_) => None,
    };
    let mut op = DiffOptions::new();
    op.pathspec(&rel)
        .disable_pathspec_match(true)
        .include_untracked(true)
        .show_untracked_content(true)
        .recurse_untracked_dirs(true)
        .context_lines(3);
    let diff = repo.diff_tree_to_workdir_with_index(arbol.as_ref(), Some(&mut op)).map_err(git)?;
    let mut r = Diferencias { texto: String::new(), agregadas: 0, quitadas: 0, binario: false, truncado: false };
    diff.print(DiffFormat::Patch, |delta, _, linea| {
        if delta.flags().is_binary() {
            r.binario = true;
        }
        let origen = linea.origin();
        match origen {
            '+' => r.agregadas += 1,
            '-' => r.quitadas += 1,
            _ => {}
        }
        if r.texto.len() >= MAX_DIFF {
            r.truncado = true;
            return true;
        }
        if matches!(origen, '+' | '-' | ' ') {
            r.texto.push(origen);
        }
        r.texto.push_str(&String::from_utf8_lossy(linea.content()));
        if !r.texto.ends_with('\n') {
            r.texto.push('\n');
        }
        true
    })
    .map_err(git)?;
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use git2::Signature;

    fn repo_con_commit(dir: &Path) -> Repository {
        let repo = Repository::init(dir).unwrap();
        fs::write(dir.join("a.txt"), "uno\ndos\n").unwrap();
        fs::create_dir(dir.join("src")).unwrap();
        fs::write(dir.join("src/lib.rs"), "fn main() {}\n").unwrap();
        fs::write(dir.join(".gitignore"), "build/\n").unwrap();
        {
            let mut idx = repo.index().unwrap();
            idx.add_all(["*"], git2::IndexAddOption::DEFAULT, None).unwrap();
            idx.write().unwrap();
            let arbol = repo.find_tree(idx.write_tree().unwrap()).unwrap();
            let firma = Signature::now("Prueba", "prueba@example.com").unwrap();
            repo.commit(Some("HEAD"), &firma, &firma, "inicio", &arbol, &[]).unwrap();
        }
        repo
    }

    #[test]
    fn fuera_de_un_repositorio_no_hay_estado() {
        let d = tempfile::tempdir().unwrap();
        // El directorio temporal podría estar dentro de un repositorio en algunos equipos: solo se
        // comprueba que no falle.
        assert!(estado(d.path()).is_ok());
    }

    #[test]
    fn estado_resume_cambios_por_hijo() {
        let d = tempfile::tempdir().unwrap();
        let _repo = repo_con_commit(d.path());
        fs::write(d.path().join("a.txt"), "uno\ndos\ntres\n").unwrap();
        fs::write(d.path().join("src/nuevo.rs"), "x").unwrap();
        fs::write(d.path().join("suelto.md"), "x").unwrap();
        fs::create_dir(d.path().join("build")).unwrap();
        fs::write(d.path().join("build/salida"), "x").unwrap();
        // Una carpeta con seguimiento que contiene algo ignorado no aparece como ignorada.
        fs::create_dir_all(d.path().join("src/build")).unwrap();
        fs::write(d.path().join("src/build/x"), "x").unwrap();

        let e = estado(d.path()).unwrap().unwrap();
        assert!(!e.separado);
        assert_eq!(e.cambios.get("a.txt"), Some(&Cambio::Modificado));
        assert_eq!(e.cambios.get("src"), Some(&Cambio::SinSeguimiento));
        assert_eq!(e.cambios.get("suelto.md"), Some(&Cambio::SinSeguimiento));
        assert_eq!(e.cambios.get("build"), Some(&Cambio::Ignorado));
        assert_eq!(e.cambios.get(".gitignore"), None);
        assert_eq!(e.total, 3);

        // Dentro de una subcarpeta solo cuentan sus hijos.
        let s = estado(&d.path().join("src")).unwrap().unwrap();
        assert_eq!(s.cambios.get("nuevo.rs"), Some(&Cambio::SinSeguimiento));
        assert_eq!(s.cambios.get("lib.rs"), None);
        assert_eq!(s.total, 1);
    }

    #[test]
    fn diff_de_un_archivo_modificado() {
        let d = tempfile::tempdir().unwrap();
        let _repo = repo_con_commit(d.path());
        fs::write(d.path().join("a.txt"), "uno\nDOS\n").unwrap();
        let r = diferencias(&d.path().join("a.txt")).unwrap();
        assert_eq!((r.agregadas, r.quitadas), (1, 1));
        assert!(r.texto.contains("-dos\n") && r.texto.contains("+DOS\n"), "{}", r.texto);
        assert!(!r.binario && !r.truncado);
        // Un archivo nuevo sin seguimiento se muestra entero como añadido.
        fs::write(d.path().join("src/otro.rs"), "a\nb\n").unwrap();
        let n = diferencias(&d.path().join("src").join("otro.rs")).unwrap();
        assert_eq!((n.agregadas, n.quitadas), (2, 0));
    }
}
