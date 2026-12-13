//! Sistema de plugins de Hialo (se implementa en la fase 8).
//!
//! Los plugins serán módulos WASM ejecutados con `wasmtime`, aislados del sistema: solo pueden hacer
//! lo que su manifiesto declara y el usuario aprueba. Las rutas que reciban se validan y normalizan.

use serde::{Deserialize, Serialize};

/// Capacidades que un plugin puede pedir. Ninguna se concede sin aprobación del usuario.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permiso {
    /// Leer metadatos (nombre, tamaño, fecha) de la carpeta actual.
    LeerMetadatos,
    /// Leer el contenido de los archivos seleccionados.
    LeerContenido,
    /// Proponer operaciones (el usuario las confirma).
    ProponerOperaciones,
}

/// Descripción de un plugin, leída de su `plugin.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifiesto {
    pub nombre: String,
    pub version: String,
    #[serde(default)]
    pub permisos: Vec<Permiso>,
}
