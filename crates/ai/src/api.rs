//! Cliente HTTP mínimo de la API de mensajes de Claude.
//!
//! No hay SDK oficial de Anthropic para Rust, así que se habla HTTP directamente: `POST /v1/messages`
//! con las cabeceras `x-api-key` y `anthropic-version`. Siempre se pide:
//! - el modelo [`crate::MODELO`] con un esfuerzo explícito (`output_config.effort`);
//! - salida estructurada (`output_config.format`) cuando la tarea espera JSON;
//! - `fallbacks: "default"`: si los filtros de seguridad del modelo rechazan la petición, la API la
//!   reintenta en el modelo de respaldo que Anthropic recomienda para ese caso.
//!
//! Se revisa `stop_reason` antes de leer el contenido: un rechazo o una respuesta cortada nunca se
//! toma por una respuesta válida.

use crate::gasto::Uso;
use crate::{Error, Resultado, MODELO};
use serde_json::{json, Value};
use std::time::Duration;

const URL_API: &str = "https://api.anthropic.com";
const VERSION_API: &str = "2026-10-21";
const BETA_RESPALDO: &str = "server-side-fallback-2026-07-01";

/// Lo que se envía. La interfaz muestra `sistema` y `usuario` tal cual antes de enviar.
#[derive(Debug, Clone)]
pub struct Peticion {
    pub sistema: String,
    pub usuario: String,
    /// Esquema JSON de la respuesta (salida estructurada) o `None` para texto libre.
    pub esquema: Option<Value>,
    /// «low», «medium» o «high».
    pub esfuerzo: &'static str,
    pub max_tokens: u32,
}

/// Cuerpo JSON de la petición.
pub fn cuerpo(p: &Peticion) -> Value {
    let mut salida = json!({ "effort": p.esfuerzo });
    if let Some(e) = &p.esquema {
        salida["format"] = json!({ "type": "json_schema", "schema": e });
    }
    json!({
        "model": MODELO,
        "max_tokens": p.max_tokens,
        "system": p.sistema,
        "messages": [{ "role": "user", "content": p.usuario }],
        "output_config": salida,
        "fallbacks": "default",
    })
}

/// Respuesta ya revisada.
#[derive(Debug, Clone, PartialEq)]
pub struct Respuesta {
    /// Texto de la respuesta (los bloques de razonamiento no se incluyen).
    pub texto: String,
    /// Modelo que respondió (puede ser el de respaldo).
    pub modelo: String,
    pub uso: Uso,
}

fn uso_de(v: &Value) -> Uso {
    let n = |k: &str| v["usage"][k].as_u64().unwrap_or(0);
    Uso { entrada: n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens"), salida: n("output_tokens") }
}

/// Interpreta una respuesta HTTP de `/v1/messages`. Devuelve también el uso cuando hay error tras
/// procesar (rechazo o respuesta cortada), porque esos tokens se cobran igual.
pub fn interpretar(estado: u16, cuerpo: &str) -> (Resultado<Respuesta>, Option<(String, Uso)>) {
    let v: Value = match serde_json::from_str(cuerpo) {
        Ok(v) => v,
        Err(_) if estado >= 400 => return (Err(error_http(estado, &Value::Null)), None),
        Err(e) => return (Err(Error::Formato(e.to_string())), None),
    };
    if estado >= 400 || v["type"] == "error" {
        return (Err(error_http(estado, &v)), None);
    }
    let modelo = v["model"].as_str().unwrap_or(MODELO).to_string();
    let uso = uso_de(&v);
    let cobrado = Some((modelo.clone(), uso));
    match v["stop_reason"].as_str() {
        Some("refusal") => return (Err(Error::Rechazo), cobrado),
        Some("max_tokens") => return (Err(Error::Incompleta), cobrado),
        _ => {}
    }
    let texto: String = v["content"]
        .as_array()
        .map(|bloques| bloques.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join(""))
        .unwrap_or_default();
    if texto.trim().is_empty() {
        return (Err(Error::Formato("respuesta vacía".into())), cobrado);
    }
    (Ok(Respuesta { texto, modelo, uso }), cobrado)
}

fn error_http(estado: u16, v: &Value) -> Error {
    let mensaje = v["error"]["message"].as_str().unwrap_or("sin detalles").chars().take(300).collect::<String>();
    match estado {
        401 => Error::ClaveInvalida,
        403 => Error::SinPermiso,
        429 => Error::Limitado,
        529 => Error::Saturado,
        _ => Error::Api(estado, mensaje),
    }
}

/// Cliente reutilizable (mantiene la conexión).
#[derive(Debug)]
pub struct Cliente {
    agente: ureq::Agent,
    base: String,
}

impl Default for Cliente {
    fn default() -> Self {
        Self::new()
    }
}

impl Cliente {
    pub fn new() -> Self {
        Self::con_base(base_por_defecto())
    }

    /// Cliente contra otra URL base (pruebas con un servidor local).
    pub fn con_base(base: String) -> Self {
        let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let local = base.starts_with("http://127.0.0.1") || base.starts_with("http://localhost");
        let mut config = ureq::Agent::config_builder();
        if local {
            config = config.proxy(None);
        }
        let agente = config
            .timeout_global(Some(Duration::from_secs(300)))
            .http_status_as_error(false)
            .tls_config(tls)
            .user_agent(concat!("Hialo/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        Self { agente, base }
    }

    /// Envía la petición. Devuelve la respuesta y, aparte, lo que se cobró (también si hubo error).
    pub fn enviar(&self, clave: &str, p: &Peticion) -> (Resultado<Respuesta>, Option<(String, Uso)>) {
        let url = format!("{}/v1/messages", self.base);
        let r = self
            .agente
            .post(&url)
            .header("x-api-key", clave)
            .header("anthropic-version", VERSION_API)
            .header("anthropic-beta", BETA_RESPALDO)
            .header("content-type", "application/json")
            .send(cuerpo(p).to_string());
        let mut r = match r {
            Ok(r) => r,
            Err(e) => return (Err(Error::Red(e.to_string())), None),
        };
        let estado = r.status().as_u16();
        let texto = match r.body_mut().with_config().limit(16 * 1024 * 1024).read_to_string() {
            Ok(t) => t,
            Err(e) => return (Err(Error::Red(e.to_string())), None),
        };
        let (res, cobrado) = interpretar(estado, &texto);
        match &res {
            Ok(r) => tracing::info!(modelo = %r.modelo, entrada = r.uso.entrada, salida = r.uso.salida, "respuesta de Claude"),
            Err(e) => tracing::warn!(estado, error = %e, "petición a Claude fallida"),
        }
        (res, cobrado)
    }

    /// Comprueba la clave sin gastar: lista un modelo.
    pub fn probar(&self, clave: &str) -> Resultado<()> {
        let url = format!("{}/v1/models?limit=1", self.base);
        let mut r = self
            .agente
            .get(&url)
            .header("x-api-key", clave)
            .header("anthropic-version", VERSION_API)
            .call()
            .map_err(|e| Error::Red(e.to_string()))?;
        let estado = r.status().as_u16();
        if estado < 400 {
            return Ok(());
        }
        let texto = r.body_mut().read_to_string().unwrap_or_default();
        Err(error_http(estado, &serde_json::from_str(&texto).unwrap_or(Value::Null)))
    }
}

/// En compilaciones de depuración, `HIALO_IA_URL` permite probar contra un servidor local. En las
/// versiones publicadas la URL es siempre la oficial.
fn base_por_defecto() -> String {
    #[cfg(debug_assertions)]
    if let Ok(u) = std::env::var("HIALO_IA_URL") {
        return u.trim_end_matches('/').to_string();
    }
    URL_API.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    fn peticion(esquema: Option<Value>) -> Peticion {
        Peticion { sistema: "sis".into(), usuario: "hola".into(), esquema, esfuerzo: "low", max_tokens: 1000 }
    }

    #[test]
    fn cuerpo_con_modelo_esfuerzo_y_respaldo() {
        let c = cuerpo(&peticion(Some(json!({"type": "object"}))));
        assert_eq!(c["model"], "claude-opus-5-5");
        assert_eq!(c["output_config"]["effort"], "low");
        assert_eq!(c["output_config"]["format"]["type"], "json_schema");
        assert_eq!(c["fallbacks"], "default");
        assert!(c.get("thinking").is_none());
        assert!(c.get("temperature").is_none());
        let sin = cuerpo(&peticion(None));
        assert!(sin["output_config"].get("format").is_none());
    }

    #[test]
    fn interpreta_respuestas() {
        let ok = r#"{"model":"claude-opus-5-5","stop_reason":"end_turn","content":[{"type":"thinking","thinking":""},{"type":"text","text":"Hola"}],"usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":2}}"#;
        let (r, c) = interpretar(200, ok);
        let r = r.unwrap();
        assert_eq!(r.texto, "Hola");
        assert_eq!(r.uso, Uso { entrada: 12, salida: 5 });
        assert!(c.is_some());

        let rechazo = r#"{"model":"claude-opus-5-5","stop_reason":"refusal","content":[],"usage":{"input_tokens":10,"output_tokens":0}}"#;
        assert!(matches!(interpretar(200, rechazo), (Err(Error::Rechazo), Some(_))));
        let cortada = r#"{"model":"x","stop_reason":"max_tokens","content":[{"type":"text","text":"{\"a\":"}],"usage":{}}"#;
        assert!(matches!(interpretar(200, cortada).0, Err(Error::Incompleta)));
        let e = r#"{"type":"error","error":{"type":"invalid_request_error","message":"malo"}}"#;
        assert!(matches!(interpretar(400, e).0, Err(Error::Api(400, m)) if m == "malo"));
        assert!(matches!(interpretar(401, "{}").0, Err(Error::ClaveInvalida)));
        assert!(matches!(interpretar(529, "<html>").0, Err(Error::Saturado)));
        assert!(matches!(interpretar(200, "<html>").0, Err(Error::Formato(_))));
    }

    /// Servidor HTTP de una sola petición: devuelve la petición recibida y responde `respuesta`.
    fn servidor(estado: u16, respuesta: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut lector = BufReader::new(s.try_clone().unwrap());
            let mut cabeceras = String::new();
            let mut largo = 0;
            loop {
                let mut linea = String::new();
                lector.read_line(&mut linea).unwrap();
                if let Some(v) = linea.to_ascii_lowercase().strip_prefix("content-length:") {
                    largo = v.trim().parse().unwrap();
                }
                if linea == "\r\n" {
                    break;
                }
                cabeceras.push_str(&linea);
            }
            let mut cuerpo = vec![0; largo];
            lector.read_exact(&mut cuerpo).unwrap();
            let mut s = s;
            write!(
                s,
                "HTTP/1.1 {estado} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{respuesta}",
                respuesta.len()
            )
            .unwrap();
            format!("{cabeceras}\n{}", String::from_utf8(cuerpo).unwrap())
        });
        (base, h)
    }

    #[test]
    fn envia_cabeceras_y_cuerpo() {
        let (base, h) = servidor(
            200,
            r#"{"model":"claude-opus-5-5","stop_reason":"end_turn","content":[{"type":"text","text":"ok"}],"usage":{"input_tokens":3,"output_tokens":1}}"#,
        );
        let c = Cliente::con_base(base);
        let (r, _) = c.enviar("sk-ant-prueba", &peticion(None));
        assert_eq!(r.unwrap().texto, "ok");
        let recibido = h.join().unwrap().to_ascii_lowercase();
        assert!(recibido.starts_with("post /v1/messages"));
        assert!(recibido.contains("x-api-key: sk-ant-prueba"));
        assert!(recibido.contains("anthropic-version: 2026-10-21"));
        assert!(recibido.contains("anthropic-beta: server-side-fallback-2026-07-01"));
        assert!(recibido.contains("\"fallbacks\":\"default\""));
    }

    #[test]
    fn clave_invalida_al_probar() {
        let (base, h) = servidor(401, r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#);
        assert!(matches!(Cliente::con_base(base).probar("sk-ant-x"), Err(Error::ClaveInvalida)));
        h.join().unwrap();
    }
}
