//! Sincronización simple en un sentido: copia lo nuevo y lo modificado de una carpeta a otra
//! (normalmente un disco externo).
//!
//! Nunca se pierde nada en el destino: lo que se va a reemplazar y, si se pide, lo que sobra se
//! mueve antes a `destino/.hialo-sync/respaldo/<milisegundos>/` (un cambio de nombre en la misma unidad,
//! instantáneo). No se usa la papelera porque en las memorias USB de Windows no existe y borraría
//! de verdad. Primero se planifica (sin tocar nada) y después se ejecuta lo planificado.

use crate::control::Control;
use crate::{Error, Resultado};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Carpeta interna en el destino (respaldos). Nunca se sincroniza ni se toca como sobrante.
pub const INTERNA: &str = ".hialo-sync";
/// Margen para comparar fechas: FAT32/exFAT guardan la hora con 2 s de resolución.
const MARGEN_MS: u64 = 2000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Perfil {
    pub id: String,
    pub nombre: String,
    pub origen: String,
    pub destino: String,
    /// Mover al respaldo lo que está en el destino pero ya no en el origen (espejo exacto).
    #[serde(default)]
    pub sobrantes: bool,
    /// Nombres de carpeta o archivo, o patrones `*.ext`, que no se copian.
    #[serde(default)]
    pub excluir: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Motivo {
    Nuevo,
    Modificado,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Copia {
    /// Ruta relativa (con `/`).
    pub ruta: String,
    pub tamano: u64,
    pub motivo: Motivo,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Plan {
    pub copias: Vec<Copia>,
    /// Rutas relativas que sobran en el destino (solo si el perfil lo pide).
    pub sobrantes: Vec<String>,
    pub bytes: u64,
    pub iguales: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Resumen {
    pub copiados: u64,
    pub respaldados: u64,
    pub bytes: u64,
    /// Carpeta donde quedó lo reemplazado o sobrante (si hubo algo).
    pub respaldo: Option<String>,
}

fn segura(p: &Path) -> bool {
    p.is_absolute() && !p.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir))
}

/// Comprueba el perfil: rutas absolutas, origen existente y carpetas que no se contienen entre sí.
pub fn validar(p: &Perfil) -> Resultado<()> {
    let (o, d) = (Path::new(&p.origen), Path::new(&p.destino));
    if p.nombre.trim().is_empty() || p.nombre.chars().count() > 80 {
        return Err(Error::Regla("El nombre debe tener entre 1 y 80 caracteres".into()));
    }
    if !p.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || p.id.is_empty() {
        return Err(Error::Regla("Identificador no válido".into()));
    }
    if !segura(o) || !segura(d) {
        return Err(Error::Regla("Las carpetas deben ser rutas completas".into()));
    }
    if !o.is_dir() {
        return Err(Error::Regla(format!("No existe la carpeta de origen: {}", p.origen)));
    }
    if o.starts_with(d) || d.starts_with(o) {
        return Err(Error::Regla("El origen y el destino no pueden estar uno dentro del otro".into()));
    }
    Ok(())
}

fn excluido(nombre: &str, excluir: &[String]) -> bool {
    nombre == INTERNA
        || nombre.starts_with(".hialo-")
        || excluir.iter().any(|x| match x.strip_prefix("*.") {
            Some(ext) => nombre.to_lowercase().ends_with(&format!(".{}", ext.to_lowercase())),
            None => x.eq_ignore_ascii_case(nombre),
        })
}

fn ms(t: std::io::Result<SystemTime>) -> u64 {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Archivos (rutas relativas con `/`) de `raiz`, sin enlaces ni exclusiones.
fn archivos(raiz: &Path, excluir: &[String], control: &Control) -> Resultado<Vec<(String, fs::Metadata)>> {
    let mut v = Vec::new();
    let mut pila = vec![(raiz.to_path_buf(), String::new())];
    while let Some((dir, rel)) = pila.pop() {
        control.punto()?;
        let Ok(lectura) = fs::read_dir(&dir) else { continue };
        for e in lectura.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let Some(n) = e.file_name().to_str().map(str::to_string) else { continue };
            if ft.is_symlink() || excluido(&n, excluir) {
                continue;
            }
            let r = if rel.is_empty() { n } else { format!("{rel}/{n}") };
            if ft.is_dir() {
                pila.push((e.path(), r));
            } else if let Ok(m) = e.metadata() {
                v.push((r, m));
            }
        }
    }
    Ok(v)
}

fn unir(base: &Path, rel: &str) -> PathBuf {
    let mut p = base.to_path_buf();
    for c in rel.split('/') {
        p.push(c);
    }
    p
}

/// Calcula qué hay que hacer, sin tocar nada.
pub fn planificar(p: &Perfil, control: &Control) -> Resultado<Plan> {
    validar(p)?;
    let (o, d) = (Path::new(&p.origen), Path::new(&p.destino));
    let mut plan = Plan::default();
    let en_origen = archivos(o, &p.excluir, control)?;
    let mut vistos = HashSet::new();
    for (rel, m) in &en_origen {
        control.punto()?;
        vistos.insert(rel.clone());
        let motivo = match fs::metadata(unir(d, rel)) {
            Err(_) => Motivo::Nuevo,
            Ok(dm) if dm.len() != m.len() || ms(m.modified()) > ms(dm.modified()) + MARGEN_MS => Motivo::Modificado,
            Ok(_) => {
                plan.iguales += 1;
                continue;
            }
        };
        plan.bytes += m.len();
        plan.copias.push(Copia { ruta: rel.clone(), tamano: m.len(), motivo });
    }
    if p.sobrantes && d.is_dir() {
        plan.sobrantes = archivos(d, &p.excluir, control)?.into_iter().map(|(r, _)| r).filter(|r| !vistos.contains(r)).collect();
        plan.sobrantes.sort();
    }
    plan.copias.sort_by(|a, b| a.ruta.cmp(&b.ruta));
    Ok(plan)
}

/// Ejecuta un plan. `elegidas` limita las copias y sobrantes a esas rutas relativas (las que el
/// usuario confirmó); todo se vuelve a comprobar contra un plan nuevo.
pub fn ejecutar(p: &Perfil, elegidas: &HashSet<String>, control: &Control, aviso: &(dyn Fn(u64, u64, &str) + Sync)) -> Resultado<Resumen> {
    let plan = planificar(p, control)?;
    let (o, d) = (Path::new(&p.origen), Path::new(&p.destino));
    fs::create_dir_all(d)?;
    let copias: Vec<&Copia> = plan.copias.iter().filter(|c| elegidas.contains(&c.ruta)).collect();
    let sobrantes: Vec<&String> = plan.sobrantes.iter().filter(|r| elegidas.contains(*r)).collect();
    let total = copias.len() as u64 + sobrantes.len() as u64;
    let marca = {
        let s = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
        format!("{s}")
    };
    let respaldo = d.join(INTERNA).join("respaldo").join(&marca);
    let mut r = Resumen::default();
    let respaldar = |rel: &str, r: &mut Resumen| -> Resultado<()> {
        let a = unir(&respaldo, rel);
        if let Some(dir) = a.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::rename(unir(d, rel), &a)?;
        r.respaldados += 1;
        r.respaldo = Some(respaldo.display().to_string());
        Ok(())
    };
    let mut hechos = 0;
    for c in copias {
        control.punto()?;
        aviso(hechos, total, &c.ruta);
        let (src, dst) = (unir(o, &c.ruta), unir(d, &c.ruta));
        let dir = dst.parent().ok_or_else(|| Error::RutaInvalida(c.ruta.clone()))?;
        fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".hialo-sync-{}.tmp", std::process::id()));
        if let Err(e) = fs::copy(&src, &tmp) {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        // La fecha del origen, para que la próxima vez se vea igual.
        if let Ok(f) = fs::File::options().write(true).open(&tmp) {
            if let Ok(t) = fs::metadata(&src).and_then(|m| m.modified()) {
                let _ = f.set_modified(t);
            }
        }
        if c.motivo == Motivo::Modificado && dst.exists() {
            if let Err(e) = respaldar(&c.ruta, &mut r) {
                let _ = fs::remove_file(&tmp);
                return Err(e);
            }
        }
        fs::rename(&tmp, &dst)?;
        r.copiados += 1;
        r.bytes += c.tamano;
        hechos += 1;
    }
    for s in sobrantes {
        control.punto()?;
        aviso(hechos, total, s);
        respaldar(s, &mut r)?;
        hechos += 1;
    }
    aviso(total, total, "");
    Ok(r)
}

/// Borra los respaldos con más de `dias` días. Devuelve cuántas carpetas borró.
pub fn podar_respaldos(destino: &Path, dias: u64) -> Resultado<usize> {
    let dir = destino.join(INTERNA).join("respaldo");
    let limite = SystemTime::now().checked_sub(Duration::from_secs(dias * 86_400)).unwrap_or(UNIX_EPOCH);
    let mut n = 0;
    let Ok(lectura) = fs::read_dir(&dir) else { return Ok(0) };
    for e in lectura.flatten() {
        let antiguo = e
            .file_name()
            .to_str()
            .and_then(|s| s.parse::<u64>().ok())
            .map(|s| UNIX_EPOCH + Duration::from_millis(s) < limite)
            .unwrap_or(false);
        if antiguo && e.file_type().is_ok_and(|t| t.is_dir()) {
            fs::remove_dir_all(e.path())?;
            n += 1;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perfil(o: &Path, d: &Path, sobrantes: bool) -> Perfil {
        Perfil {
            id: "p1".into(),
            nombre: "Copia".into(),
            origen: o.display().to_string(),
            destino: d.display().to_string(),
            sobrantes,
            excluir: vec!["*.tmp".into(), "node_modules".into()],
        }
    }

    fn todas(p: &Plan) -> HashSet<String> {
        p.copias.iter().map(|c| c.ruta.clone()).chain(p.sobrantes.iter().cloned()).collect()
    }

    #[test]
    fn planifica_copia_y_respalda() {
        let t = tempfile::tempdir().unwrap();
        let (o, d) = (t.path().join("o"), t.path().join("usb"));
        fs::create_dir_all(o.join("sub")).unwrap();
        fs::create_dir_all(o.join("node_modules")).unwrap();
        fs::write(o.join("a.txt"), "a").unwrap();
        fs::write(o.join("sub").join("b.txt"), "b").unwrap();
        fs::write(o.join("x.tmp"), "x").unwrap();
        fs::write(o.join("node_modules").join("m.js"), "m").unwrap();
        let p = perfil(&o, &d, true);

        let plan = planificar(&p, &Control::new()).unwrap();
        assert_eq!(plan.copias.iter().map(|c| c.ruta.as_str()).collect::<Vec<_>>(), ["a.txt", "sub/b.txt"]);
        assert!(plan.copias.iter().all(|c| c.motivo == Motivo::Nuevo));
        let r = ejecutar(&p, &todas(&plan), &Control::new(), &|_, _, _| {}).unwrap();
        assert_eq!((r.copiados, r.respaldados), (2, 0));
        assert_eq!(fs::read_to_string(d.join("sub").join("b.txt")).unwrap(), "b");

        // Sin cambios: nada que hacer.
        let plan = planificar(&p, &Control::new()).unwrap();
        assert!(plan.copias.is_empty() && plan.sobrantes.is_empty());
        assert_eq!(plan.iguales, 2);

        // Un archivo cambia y otro desaparece del origen: lo viejo va al respaldo, no se borra.
        fs::write(o.join("a.txt"), "a nueva").unwrap();
        fs::remove_file(o.join("sub").join("b.txt")).unwrap();
        let plan = planificar(&p, &Control::new()).unwrap();
        assert_eq!(plan.copias[0].motivo, Motivo::Modificado);
        assert_eq!(plan.sobrantes, ["sub/b.txt"]);
        let r = ejecutar(&p, &todas(&plan), &Control::new(), &|_, _, _| {}).unwrap();
        assert_eq!((r.copiados, r.respaldados), (1, 2));
        assert_eq!(fs::read_to_string(d.join("a.txt")).unwrap(), "a nueva");
        assert!(!d.join("sub").join("b.txt").exists());
        let resp = PathBuf::from(r.respaldo.unwrap());
        assert_eq!(fs::read_to_string(resp.join("a.txt")).unwrap(), "a");
        assert_eq!(fs::read_to_string(resp.join("sub").join("b.txt")).unwrap(), "b");
        // La carpeta interna nunca cuenta como sobrante.
        assert!(planificar(&p, &Control::new()).unwrap().sobrantes.is_empty());
        assert_eq!(podar_respaldos(&d, 30).unwrap(), 0);
    }

    #[test]
    fn solo_lo_elegido_y_validacion() {
        let t = tempfile::tempdir().unwrap();
        let (o, d) = (t.path().join("o"), t.path().join("d"));
        fs::create_dir_all(&o).unwrap();
        fs::write(o.join("a.txt"), "a").unwrap();
        fs::write(o.join("b.txt"), "b").unwrap();
        let p = perfil(&o, &d, false);
        let elegidas: HashSet<String> = ["b.txt".to_string()].into();
        ejecutar(&p, &elegidas, &Control::new(), &|_, _, _| {}).unwrap();
        assert!(!d.join("a.txt").exists() && d.join("b.txt").exists());

        assert!(validar(&perfil(&o, &o.join("dentro"), false)).is_err());
        assert!(validar(&perfil(Path::new("relativa"), &d, false)).is_err());
        assert!(validar(&Perfil { id: "../x".into(), ..perfil(&o, &d, false) }).is_err());
    }
}
