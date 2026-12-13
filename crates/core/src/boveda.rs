//! Bóveda cifrada opcional.
//!
//! Una bóveda es una carpeta `Nombre.boveda` con:
//! - `boveda.hialo`: parámetros de Argon2id, sal y la clave maestra cifrada con la clave derivada de
//!   la contraseña (XChaCha20-Poly1305).
//! - `indice.bin`: la lista de archivos (nombres, tamaños, fechas), cifrada con la clave maestra.
//! - `datos/<id>.bin`: cada archivo cifrado por bloques de 64 KB con la construcción STREAM
//!   (XChaCha20-Poly1305, crate `aead-stream`); el id va como dato asociado, así un bloque o un
//!   archivo no se puede cambiar de sitio, recortar ni reordenar sin que se detecte.
//!
//! Toda la criptografía viene de RustCrypto (`chacha20poly1305`, auditado por NCC Group; `argon2`);
//! aquí solo se combinan sus piezas. La contraseña nunca se guarda ni se registra y la clave se borra
//! de la memoria al cerrar. Si se olvida la contraseña, el contenido no se puede recuperar.

use crate::control::Control;
use crate::{operaciones, Error, Resultado};
use aead_stream::{DecryptorBE32, EncryptorBE32, StreamBE32};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

pub const EXTENSION: &str = "boveda";
const CABECERA: &str = "boveda.hialo";
const INDICE: &str = "indice.bin";
const DATOS: &str = "datos";
const PAPELERA: &str = "papelera";
const MAGIA: &[u8; 4] = b"HLV1";
const BLOQUE: usize = 64 * 1024;
const ETIQUETA: usize = 16;
const PREFIJO: usize = 19;
const AAD_CLAVE: &[u8] = b"hialo-boveda-clave-v1";
const AAD_INDICE: &[u8] = b"hialo-boveda-indice-v1";
pub const MIN_CONTRASENA: usize = 8;

type Stream = StreamBE32<XChaCha20Poly1305>;

#[derive(Serialize, Deserialize)]
struct Cabecera {
    formato: u32,
    kdf: Kdf,
    /// Nonce (24 bytes) y clave maestra cifrada, en hexadecimal.
    clave: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct Kdf {
    algoritmo: String,
    memoria_kib: u32,
    iteraciones: u32,
    paralelismo: u32,
    sal: String,
}

/// Un archivo dentro de la bóveda.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Elemento {
    pub id: String,
    /// Ruta dentro de la bóveda, con `/` (p. ej. `fotos/dni.jpg`).
    pub ruta: String,
    pub tamano: u64,
    pub modificado: u64,
    pub agregado: u64,
    /// Si está en la papelera de la bóveda, desde cuándo (ms).
    #[serde(default)]
    pub eliminado: Option<u64>,
}

/// Bóveda abierta. La clave maestra vive aquí y se borra de la memoria al soltarla.
pub struct Boveda {
    dir: PathBuf,
    clave: Zeroizing<[u8; 32]>,
    elementos: Vec<Elemento>,
}

impl std::fmt::Debug for Boveda {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Boveda").field("dir", &self.dir).field("elementos", &self.elementos.len()).finish_non_exhaustive()
    }
}

fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn aleatorio<const N: usize>() -> Resultado<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|e| Error::Boveda(format!("No hay generador aleatorio del sistema: {e}")))?;
    Ok(b)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn de_hex(s: &str) -> Resultado<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return Err(danada());
    }
    (0..s.len()).step_by(2).map(|i| s.get(i..i + 2).and_then(|p| u8::from_str_radix(p, 16).ok()).ok_or_else(danada)).collect()
}

fn danada() -> Error {
    Error::Boveda("La bóveda está dañada o fue manipulada".into())
}

fn incorrecta() -> Error {
    Error::Boveda("Contraseña incorrecta".into())
}

fn escribir_atomico(ruta: &Path, datos: &[u8]) -> Resultado<()> {
    let tmp = ruta.with_extension("tmp");
    {
        let mut f = File::create(&tmp)?;
        f.write_all(datos)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, ruta)?;
    Ok(())
}

/// Clave de 32 bytes derivada de la contraseña con Argon2id.
fn derivar(contrasena: &str, kdf: &Kdf) -> Resultado<Zeroizing<[u8; 32]>> {
    // Límites para que un archivo manipulado no pueda pedir memoria o tiempo desorbitados.
    if kdf.algoritmo != "argon2id" || kdf.memoria_kib > 1024 * 1024 || kdf.iteraciones > 20 || kdf.paralelismo > 16 {
        return Err(danada());
    }
    let params = Params::new(kdf.memoria_kib, kdf.iteraciones, kdf.paralelismo, Some(32)).map_err(|_| danada())?;
    let sal = de_hex(&kdf.sal)?;
    let mut k = Zeroizing::new([0u8; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(contrasena.as_bytes(), &sal, k.as_mut())
        .map_err(|e| Error::Boveda(format!("No se pudo derivar la clave: {e}")))?;
    Ok(k)
}

fn envolver(kek: &[u8; 32], maestra: &[u8; 32]) -> Resultado<String> {
    let nonce: [u8; 24] = aleatorio()?;
    let ct = XChaCha20Poly1305::new(&Key::from(*kek))
        .encrypt(&XNonce::from(nonce), Payload { msg: maestra, aad: AAD_CLAVE })
        .map_err(|_| Error::Boveda("No se pudo cifrar la clave".into()))?;
    Ok(format!("{}{}", hex(&nonce), hex(&ct)))
}

fn desenvolver(kek: &[u8; 32], envuelta: &str) -> Resultado<Zeroizing<[u8; 32]>> {
    let b = de_hex(envuelta)?;
    if b.len() != 24 + 32 + ETIQUETA {
        return Err(danada());
    }
    let mut nonce = [0u8; 24];
    nonce.copy_from_slice(&b[..24]);
    let pt = Zeroizing::new(
        XChaCha20Poly1305::new(&Key::from(*kek))
            .decrypt(&XNonce::from(nonce), Payload { msg: &b[24..], aad: AAD_CLAVE })
            .map_err(|_| incorrecta())?,
    );
    let mut k = Zeroizing::new([0u8; 32]);
    k.copy_from_slice(&pt);
    Ok(k)
}

fn leer_cabecera(dir: &Path) -> Resultado<Cabecera> {
    let t = fs::read_to_string(dir.join(CABECERA))?;
    let c: Cabecera = serde_json::from_str(&t).map_err(|_| danada())?;
    if c.formato != 1 {
        return Err(Error::Boveda("Formato de bóveda no compatible".into()));
    }
    Ok(c)
}

/// La carpeta es una bóveda de Hialo.
pub fn es_boveda(dir: &Path) -> bool {
    dir.join(CABECERA).is_file()
}

/// Normaliza una ruta interna: `/` como separador, sin componentes vacíos, `.` ni `..`, y con nombres válidos.
pub fn ruta_interna(r: &str) -> Resultado<String> {
    let partes: Vec<&str> = r.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    if partes.is_empty() {
        return Err(Error::NombreInvalido);
    }
    for p in &partes {
        if *p == "." || *p == ".." {
            return Err(Error::NombreInvalido);
        }
        operaciones::validar_nombre(p)?;
    }
    Ok(partes.join("/"))
}

/// Lee hasta llenar `buf` o llegar al final. Devuelve los bytes leídos.
fn llenar(r: &mut impl Read, buf: &mut [u8]) -> Resultado<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

impl Boveda {
    /// Crea una bóveda nueva en `dir` (que no debe existir o estar vacía).
    pub fn crear(dir: &Path, contrasena: &str) -> Resultado<Self> {
        // 64 MiB y 3 pasadas: lo recomendado para Argon2id en equipos de escritorio.
        Self::crear_con(dir, contrasena, 64 * 1024, 3)
    }

    fn crear_con(dir: &Path, contrasena: &str, memoria_kib: u32, iteraciones: u32) -> Resultado<Self> {
        if contrasena.chars().count() < MIN_CONTRASENA {
            return Err(Error::Boveda(format!("La contraseña debe tener al menos {MIN_CONTRASENA} caracteres")));
        }
        if dir.exists() && fs::read_dir(dir)?.next().is_some() {
            return Err(Error::YaExiste);
        }
        fs::create_dir_all(dir.join(DATOS))?;
        fs::create_dir_all(dir.join(PAPELERA))?;
        let kdf = Kdf { algoritmo: "argon2id".into(), memoria_kib, iteraciones, paralelismo: 1, sal: hex(&aleatorio::<16>()?) };
        let maestra = Zeroizing::new(aleatorio::<32>()?);
        let kek = derivar(contrasena, &kdf)?;
        let cab = Cabecera { formato: 1, clave: envolver(&kek, &maestra)?, kdf };
        let texto = serde_json::to_string_pretty(&cab).map_err(|e| Error::Boveda(e.to_string()))?;
        escribir_atomico(&dir.join(CABECERA), texto.as_bytes())?;
        let b = Self { dir: dir.to_path_buf(), clave: maestra, elementos: Vec::new() };
        b.guardar_indice()?;
        Ok(b)
    }

    /// Abre una bóveda con su contraseña.
    pub fn abrir(dir: &Path, contrasena: &str) -> Resultado<Self> {
        let cab = leer_cabecera(dir)?;
        let kek = derivar(contrasena, &cab.kdf)?;
        let clave = desenvolver(&kek, &cab.clave)?;
        let mut b = Self { dir: dir.to_path_buf(), clave, elementos: Vec::new() };
        b.elementos = b.leer_indice()?;
        Ok(b)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn aead(&self) -> XChaCha20Poly1305 {
        XChaCha20Poly1305::new(&Key::from(*self.clave))
    }

    fn guardar_indice(&self) -> Resultado<()> {
        let json = Zeroizing::new(serde_json::to_vec(&self.elementos).map_err(|e| Error::Boveda(e.to_string()))?);
        let nonce: [u8; 24] = aleatorio()?;
        let ct = self.aead().encrypt(&XNonce::from(nonce), Payload { msg: &json, aad: AAD_INDICE }).map_err(|_| danada())?;
        let mut datos = nonce.to_vec();
        datos.extend_from_slice(&ct);
        escribir_atomico(&self.dir.join(INDICE), &datos)
    }

    fn leer_indice(&self) -> Resultado<Vec<Elemento>> {
        let b = fs::read(self.dir.join(INDICE))?;
        if b.len() < 24 + ETIQUETA {
            return Err(danada());
        }
        let mut nonce = [0u8; 24];
        nonce.copy_from_slice(&b[..24]);
        let pt =
            Zeroizing::new(self.aead().decrypt(&XNonce::from(nonce), Payload { msg: &b[24..], aad: AAD_INDICE }).map_err(|_| danada())?);
        serde_json::from_slice(&pt).map_err(|_| danada())
    }

    /// Archivos de la bóveda (sin los de su papelera).
    pub fn elementos(&self) -> Vec<Elemento> {
        self.elementos.iter().filter(|e| e.eliminado.is_none()).cloned().collect()
    }

    /// Archivos en la papelera de la bóveda.
    pub fn papelera(&self) -> Vec<Elemento> {
        self.elementos.iter().filter(|e| e.eliminado.is_some()).cloned().collect()
    }

    fn datos(&self, id: &str) -> PathBuf {
        self.dir.join(DATOS).join(format!("{id}.bin"))
    }

    fn en_papelera(&self, id: &str) -> PathBuf {
        self.dir.join(PAPELERA).join(format!("{id}.bin"))
    }

    fn ruta_libre(&self, ruta: &str) -> String {
        if !self.elementos.iter().any(|e| e.eliminado.is_none() && e.ruta == ruta) {
            return ruta.to_string();
        }
        let (dir, nombre) = ruta.rsplit_once('/').map(|(d, n)| (format!("{d}/"), n)).unwrap_or((String::new(), ruta));
        let (base, ext) =
            nombre.rsplit_once('.').filter(|(b, _)| !b.is_empty()).map(|(b, e)| (b, format!(".{e}"))).unwrap_or((nombre, String::new()));
        (2..)
            .map(|i| format!("{dir}{base} ({i}){ext}"))
            .find(|c| !self.elementos.iter().any(|e| e.eliminado.is_none() && e.ruta == *c))
            .unwrap_or_default()
    }

    /// Cifra `archivo` dentro de la bóveda como `ruta` y comprueba que se puede descifrar igual
    /// antes de anotarlo. El original no se toca: quitarlo es decisión de quien llama.
    pub fn agregar(&mut self, archivo: &Path, ruta: &str, control: &Control) -> Resultado<Elemento> {
        let ruta = self.ruta_libre(&ruta_interna(ruta)?);
        let m = fs::metadata(archivo)?;
        if !m.is_file() {
            return Err(Error::RutaInvalida(archivo.display().to_string()));
        }
        let id = hex(&aleatorio::<16>()?);
        let destino = self.datos(&id);
        let tmp = self.dir.join(DATOS).join(format!(".tmp-{id}"));
        let r = self.cifrar(archivo, &tmp, &id, control).and_then(|hash| {
            // Verificación: se descifra todo y se compara el hash con el del original leído.
            let mut h = blake3::Hasher::new();
            self.descifrar(&tmp, &id, &mut h, control)?;
            if h.finalize() != hash {
                return Err(Error::Boveda("La verificación del cifrado falló; no se agregó el archivo".into()));
            }
            fs::rename(&tmp, &destino)?;
            Ok(())
        });
        if let Err(e) = r {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        let modificado = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0);
        let e = Elemento { id, ruta, tamano: m.len(), modificado, agregado: ahora(), eliminado: None };
        self.elementos.push(e.clone());
        if let Err(err) = self.guardar_indice() {
            self.elementos.pop();
            let _ = fs::remove_file(&destino);
            return Err(err);
        }
        Ok(e)
    }

    /// Cifra por bloques. Devuelve el hash BLAKE3 del texto en claro leído.
    fn cifrar(&self, archivo: &Path, salida: &Path, id: &str, control: &Control) -> Resultado<blake3::Hash> {
        let prefijo: [u8; PREFIJO] = aleatorio()?;
        let mut enc = Some(EncryptorBE32::<XChaCha20Poly1305>::new(
            &Key::from(*self.clave),
            &aead_stream::Nonce::<XChaCha20Poly1305, Stream>::from(prefijo),
        ));
        let mut entrada = File::open(archivo)?;
        let mut out = File::create(salida)?;
        out.write_all(MAGIA)?;
        out.write_all(&prefijo)?;
        let mut h = blake3::Hasher::new();
        let mut actual = Zeroizing::new(vec![0u8; BLOQUE]);
        let mut siguiente = Zeroizing::new(vec![0u8; BLOQUE]);
        let mut n = llenar(&mut entrada, &mut actual)?;
        loop {
            control.punto()?;
            h.update(&actual[..n]);
            let m = if n == BLOQUE { llenar(&mut entrada, &mut siguiente)? } else { 0 };
            let ultimo = m == 0;
            let carga = Payload { msg: &actual[..n], aad: id.as_bytes() };
            let fallo = || Error::Boveda("No se pudo cifrar".into());
            // `encrypt_last` consume el cifrador: después del último bloque no se puede cifrar más.
            let ct = if ultimo {
                enc.take().ok_or_else(fallo)?.encrypt_last(carga)
            } else {
                enc.as_mut().ok_or_else(fallo)?.encrypt_next(carga)
            }
            .map_err(|_| fallo())?;
            out.write_all(&ct)?;
            if ultimo {
                break;
            }
            std::mem::swap(&mut actual, &mut siguiente);
            n = m;
        }
        out.sync_all()?;
        Ok(h.finalize())
    }

    /// Descifra `archivo` escribiendo el texto en claro en `salida`. Falla si algo fue alterado,
    /// recortado o cambiado de sitio.
    fn descifrar(&self, archivo: &Path, id: &str, salida: &mut impl Write, control: &Control) -> Resultado<()> {
        let mut f = File::open(archivo)?;
        let mut cab = [0u8; 4 + PREFIJO];
        if llenar(&mut f, &mut cab)? != cab.len() || &cab[..4] != MAGIA {
            return Err(danada());
        }
        let mut prefijo = [0u8; PREFIJO];
        prefijo.copy_from_slice(&cab[4..]);
        let mut dec = Some(DecryptorBE32::<XChaCha20Poly1305>::new(
            &Key::from(*self.clave),
            &aead_stream::Nonce::<XChaCha20Poly1305, Stream>::from(prefijo),
        ));
        let tam = BLOQUE + ETIQUETA;
        let mut actual = vec![0u8; tam];
        let mut siguiente = vec![0u8; tam];
        let mut n = llenar(&mut f, &mut actual)?;
        loop {
            control.punto()?;
            if n < ETIQUETA {
                return Err(danada());
            }
            let m = if n == tam { llenar(&mut f, &mut siguiente)? } else { 0 };
            let ultimo = m == 0;
            let carga = Payload { msg: &actual[..n], aad: id.as_bytes() };
            let pt = Zeroizing::new(
                if ultimo {
                    dec.take().ok_or_else(danada)?.decrypt_last(carga)
                } else {
                    dec.as_mut().ok_or_else(danada)?.decrypt_next(carga)
                }
                .map_err(|_| danada())?,
            );
            salida.write_all(&pt)?;
            if ultimo {
                return Ok(());
            }
            std::mem::swap(&mut actual, &mut siguiente);
            n = m;
        }
    }

    fn buscar(&self, id: &str) -> Resultado<&Elemento> {
        self.elementos.iter().find(|e| e.id == id).ok_or_else(|| Error::Boveda("Ese archivo no está en la bóveda".into()))
    }

    /// Descifra un archivo dentro de `carpeta` (conservando su ruta interna). Nunca sobrescribe:
    /// si ya existe, añade « (2)». Devuelve dónde quedó.
    pub fn extraer(&self, id: &str, carpeta: &Path, control: &Control) -> Resultado<PathBuf> {
        let e = self.buscar(id)?.clone();
        let origen = if e.eliminado.is_some() { self.en_papelera(id) } else { self.datos(id) };
        let mut destino = carpeta.to_path_buf();
        for p in ruta_interna(&e.ruta)?.split('/') {
            destino.push(p);
        }
        let dir = destino.parent().ok_or_else(|| Error::RutaInvalida(e.ruta.clone()))?.to_path_buf();
        fs::create_dir_all(&dir)?;
        let mut final_ = destino.clone();
        let mut i = 2;
        while final_.exists() {
            let base = destino.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let ext = destino.extension().map(|x| format!(".{}", x.to_string_lossy())).unwrap_or_default();
            final_ = dir.join(format!("{base} ({i}){ext}"));
            i += 1;
        }
        let tmp = dir.join(format!(".hialo-descifrando-{id}"));
        let r = (|| {
            let mut out = File::create(&tmp)?;
            self.descifrar(&origen, id, &mut out, control)?;
            out.sync_all()?;
            if e.modificado > 0 {
                let _ = out.set_modified(UNIX_EPOCH + std::time::Duration::from_millis(e.modificado));
            }
            drop(out);
            fs::rename(&tmp, &final_)?;
            Ok(())
        })();
        if let Err(err) = r {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        Ok(final_)
    }

    /// Mueve archivos a la papelera de la bóveda (se pueden recuperar).
    pub fn quitar(&mut self, ids: &[String]) -> Resultado<()> {
        let t = ahora();
        for id in ids {
            let i = self
                .elementos
                .iter()
                .position(|e| &e.id == id && e.eliminado.is_none())
                .ok_or_else(|| Error::Boveda("Ese archivo no está en la bóveda".into()))?;
            fs::rename(self.datos(id), self.en_papelera(id))?;
            self.elementos[i].eliminado = Some(t);
        }
        self.guardar_indice()
    }

    /// Saca archivos de la papelera de la bóveda.
    pub fn recuperar(&mut self, ids: &[String]) -> Resultado<()> {
        for id in ids {
            let i = self
                .elementos
                .iter()
                .position(|e| &e.id == id && e.eliminado.is_some())
                .ok_or_else(|| Error::Boveda("Ese archivo no está en la papelera".into()))?;
            fs::rename(self.en_papelera(id), self.datos(id))?;
            let ruta = self.ruta_libre(&self.elementos[i].ruta.clone());
            self.elementos[i].ruta = ruta;
            self.elementos[i].eliminado = None;
        }
        self.guardar_indice()
    }

    /// Borra para siempre lo que está en la papelera de la bóveda. Devuelve cuántos archivos borró.
    pub fn vaciar_papelera(&mut self) -> Resultado<usize> {
        let fuera: Vec<String> = self.papelera().into_iter().map(|e| e.id).collect();
        for id in &fuera {
            let _ = fs::remove_file(self.en_papelera(id));
        }
        self.elementos.retain(|e| e.eliminado.is_none());
        self.guardar_indice()?;
        Ok(fuera.len())
    }

    /// Cambia la contraseña: la clave maestra es la misma, solo se vuelve a envolver.
    pub fn cambiar_contrasena(&self, actual: &str, nueva: &str) -> Resultado<()> {
        if nueva.chars().count() < MIN_CONTRASENA {
            return Err(Error::Boveda(format!("La contraseña debe tener al menos {MIN_CONTRASENA} caracteres")));
        }
        let cab = leer_cabecera(&self.dir)?;
        let comprobada = desenvolver(&*derivar(actual, &cab.kdf)?, &cab.clave)?;
        if *comprobada != *self.clave {
            return Err(incorrecta());
        }
        let kdf = Kdf { sal: hex(&aleatorio::<16>()?), ..cab.kdf };
        let nueva_cab = Cabecera { formato: 1, clave: envolver(&*derivar(nueva, &kdf)?, &self.clave)?, kdf };
        let texto = serde_json::to_string_pretty(&nueva_cab).map_err(|e| Error::Boveda(e.to_string()))?;
        escribir_atomico(&self.dir.join(CABECERA), texto.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PW: &str = "correcto caballo";

    fn nueva(d: &Path) -> Boveda {
        // Parámetros mínimos para que las pruebas vayan rápido.
        Boveda::crear_con(&d.join("Secreta.boveda"), PW, 1024, 1).unwrap()
    }

    fn ida_y_vuelta(b: &mut Boveda, d: &Path, contenido: &[u8], nombre: &str) {
        let f = d.join(nombre);
        fs::write(&f, contenido).unwrap();
        let e = b.agregar(&f, nombre, &Control::new()).unwrap();
        let out = b.extraer(&e.id, &d.join("salida"), &Control::new()).unwrap();
        assert_eq!(fs::read(out).unwrap(), contenido, "{nombre}");
    }

    #[test]
    fn crear_abrir_y_contrasena_incorrecta() {
        let d = tempfile::tempdir().unwrap();
        assert!(Boveda::crear_con(&d.path().join("x.boveda"), "corta", 1024, 1).is_err());
        let mut b = nueva(d.path());
        assert!(es_boveda(b.dir()));
        ida_y_vuelta(&mut b, d.path(), b"hola", "a.txt");
        let dir = b.dir().to_path_buf();
        drop(b);
        let b = Boveda::abrir(&dir, PW).unwrap();
        assert_eq!(b.elementos().len(), 1);
        assert_eq!(Boveda::abrir(&dir, "otra contraseña").unwrap_err().to_string(), "Contraseña incorrecta");
        // Ni el nombre ni el contenido aparecen en claro en el disco.
        for e in fs::read_dir(&dir).unwrap().flatten().chain(fs::read_dir(dir.join(DATOS)).unwrap().flatten()) {
            if e.path().is_file() {
                let b = fs::read(e.path()).unwrap();
                assert!(!b.windows(5).any(|w| w == b"a.txt"));
                assert!(!b.windows(4).any(|w| w == b"hola"));
            }
        }
        // Crear encima de una carpeta con contenido no se permite.
        assert!(Boveda::crear_con(&dir, PW, 1024, 1).is_err());
    }

    #[test]
    fn archivos_vacios_grandes_y_exactos() {
        let d = tempfile::tempdir().unwrap();
        let mut b = nueva(d.path());
        ida_y_vuelta(&mut b, d.path(), b"", "vacio.bin");
        ida_y_vuelta(&mut b, d.path(), &vec![7u8; BLOQUE], "justo.bin");
        let grande: Vec<u8> = (0..BLOQUE * 3 + 123).map(|i| (i % 251) as u8).collect();
        ida_y_vuelta(&mut b, d.path(), &grande, "grande.bin");
        // Extraer dos veces no sobrescribe.
        let id = b.elementos()[0].id.clone();
        let a1 = b.extraer(&id, &d.path().join("salida"), &Control::new()).unwrap();
        assert!(a1.file_name().unwrap().to_string_lossy().contains("(2)"));
    }

    #[test]
    fn detecta_manipulaciones() {
        let d = tempfile::tempdir().unwrap();
        let mut b = nueva(d.path());
        let datos: Vec<u8> = (0..BLOQUE * 2 + 10).map(|i| i as u8).collect();
        for n in ["a.bin", "b.bin"] {
            fs::write(d.path().join(n), &datos).unwrap();
            b.agregar(&d.path().join(n), n, &Control::new()).unwrap();
        }
        let (ia, ib) = (b.elementos()[0].id.clone(), b.elementos()[1].id.clone());
        let (fa, fb) = (b.datos(&ia), b.datos(&ib));
        let original = fs::read(&fa).unwrap();
        let salida = d.path().join("salida");

        // Un byte cambiado.
        let mut m = original.clone();
        m[100] ^= 1;
        fs::write(&fa, &m).unwrap();
        assert!(b.extraer(&ia, &salida, &Control::new()).is_err());
        // Recortado al final (se quita el último bloque).
        fs::write(&fa, &original[..4 + PREFIJO + 2 * (BLOQUE + ETIQUETA)]).unwrap();
        assert!(b.extraer(&ia, &salida, &Control::new()).is_err());
        // El archivo de otro id en su lugar.
        fs::copy(&fb, &fa).unwrap();
        assert!(b.extraer(&ia, &salida, &Control::new()).is_err());
        // No queda ningún archivo a medio descifrar.
        assert!(fs::read_dir(&salida).map(|r| r.count()).unwrap_or(0) == 0);
        fs::write(&fa, &original).unwrap();
        assert!(b.extraer(&ia, &salida, &Control::new()).is_ok());
        // Índice manipulado.
        let mut idx = fs::read(b.dir().join(INDICE)).unwrap();
        let k = idx.len() - 1;
        idx[k] ^= 1;
        fs::write(b.dir().join(INDICE), idx).unwrap();
        assert!(Boveda::abrir(b.dir(), PW).is_err());
    }

    #[test]
    fn papelera_rutas_y_cambio_de_contrasena() {
        let d = tempfile::tempdir().unwrap();
        let mut b = nueva(d.path());
        fs::write(d.path().join("x.txt"), "x").unwrap();
        assert!(b.agregar(&d.path().join("x.txt"), "../fuera.txt", &Control::new()).is_err());
        let e1 = b.agregar(&d.path().join("x.txt"), "docs\\x.txt", &Control::new()).unwrap();
        assert_eq!(e1.ruta, "docs/x.txt");
        let e2 = b.agregar(&d.path().join("x.txt"), "docs/x.txt", &Control::new()).unwrap();
        assert_eq!(e2.ruta, "docs/x (2).txt");

        b.quitar(std::slice::from_ref(&e1.id)).unwrap();
        assert_eq!((b.elementos().len(), b.papelera().len()), (1, 1));
        b.recuperar(std::slice::from_ref(&e1.id)).unwrap();
        assert_eq!(b.papelera().len(), 0);
        b.quitar(std::slice::from_ref(&e2.id)).unwrap();
        assert_eq!(b.vaciar_papelera().unwrap(), 1);
        assert!(!b.en_papelera(&e2.id).exists());

        assert!(b.cambiar_contrasena("mal", "nueva contraseña").is_err());
        b.cambiar_contrasena(PW, "nueva contraseña").unwrap();
        assert!(Boveda::abrir(b.dir(), PW).is_err());
        let b2 = Boveda::abrir(b.dir(), "nueva contraseña").unwrap();
        assert_eq!(b2.elementos().len(), 1);
        assert_eq!(ruta_interna("a/./b").ok(), None);
    }
}
