//! La clave de API en el almacén seguro del sistema: Administrador de credenciales en Windows,
//! Llavero en macOS y Secret Service (GNOME Keyring, KWallet) en Linux.
//!
//! La clave nunca se escribe en archivos de Hialo ni en los registros, y nunca vuelve a la interfaz:
//! esta solo puede guardarla, borrarla o preguntar si existe.

use crate::{Error, Resultado};
use keyring_core::{CredentialStore, Entry};
use std::sync::Arc;
use zeroize::Zeroizing;

const SERVICIO: &str = "Hialo";
const CUENTA: &str = "anthropic-api-key";

/// Acceso a la clave guardada.
#[derive(Debug)]
pub struct AlmacenClave {
    almacen: Result<Arc<CredentialStore>, String>,
}

impl AlmacenClave {
    /// El almacén del sistema operativo. Si no está disponible, cada operación lo explica.
    pub fn sistema() -> Self {
        Self { almacen: almacen_del_sistema().map_err(|e| e.to_string()) }
    }

    /// Un almacén concreto (en pruebas, el simulado de `keyring-core`).
    pub fn con(almacen: Arc<CredentialStore>) -> Self {
        Self { almacen: Ok(almacen) }
    }

    fn entrada(&self) -> Resultado<Entry> {
        let a = self.almacen.as_ref().map_err(|e| Error::Almacen(e.clone()))?;
        Entry::new_in_store(a, SERVICIO, CUENTA).map_err(|e| Error::Almacen(e.to_string()))
    }

    pub fn guardar(&self, clave: &str) -> Resultado<()> {
        let clave = validar_formato(clave)?;
        self.entrada()?.set_password(clave).map_err(|e| Error::Almacen(e.to_string()))?;
        tracing::info!("clave de API guardada en el almacén del sistema");
        Ok(())
    }

    pub fn leer(&self) -> Resultado<Zeroizing<String>> {
        match self.entrada()?.get_password() {
            Ok(c) => Ok(Zeroizing::new(c)),
            Err(keyring_core::Error::NoEntry) => Err(Error::SinClave),
            Err(e) => Err(Error::Almacen(e.to_string())),
        }
    }

    pub fn existe(&self) -> bool {
        self.leer().is_ok()
    }

    pub fn borrar(&self) -> Resultado<()> {
        match self.entrada()?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => {
                tracing::info!("clave de API borrada del almacén del sistema");
                Ok(())
            }
            Err(e) => Err(Error::Almacen(e.to_string())),
        }
    }
}

/// Comprueba la forma de una clave de Anthropic sin enviarla a ningún sitio.
pub fn validar_formato(clave: &str) -> Resultado<&str> {
    let c = clave.trim();
    if c.is_empty() {
        return Err(Error::ClaveMalFormada("Escribe la clave de API."));
    }
    if !c.starts_with("sk-ant-") {
        return Err(Error::ClaveMalFormada("Las claves de API de Anthropic empiezan por «sk-ant-»."));
    }
    if c.len() > 512 || !c.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::ClaveMalFormada("La clave tiene caracteres que no corresponden a una clave de API."));
    }
    Ok(c)
}

#[cfg(target_os = "windows")]
fn almacen_del_sistema() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

#[cfg(target_os = "macos")]
fn almacen_del_sistema() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn almacen_del_sistema() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(zbus_secret_service_keyring_store::Store::new()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn almacen() -> AlmacenClave {
        AlmacenClave::con(keyring_core::mock::Store::new().unwrap())
    }

    #[test]
    fn guardar_leer_borrar() {
        let a = almacen();
        assert!(matches!(a.leer(), Err(Error::SinClave)));
        assert!(!a.existe());
        a.guardar("  sk-ant-api03-abcDEF_123  ").unwrap();
        assert_eq!(a.leer().unwrap().as_str(), "sk-ant-api03-abcDEF_123");
        a.borrar().unwrap();
        assert!(!a.existe());
        a.borrar().unwrap();
    }

    #[test]
    fn rechaza_claves_raras() {
        for mala in ["", "   ", "hola", "sk-ant-con espacio", "sk-ant-ñ"] {
            assert!(validar_formato(mala).is_err(), "{mala}");
        }
        assert!(almacen().guardar("hola").is_err());
    }
}
