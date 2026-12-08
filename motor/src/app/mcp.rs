//! Servidor MCP (Model Context Protocol) por stdio para agentes IA: `suite-electrica mcp`.
//!
//! JSON-RPC 2.0, un mensaje por línea. Expone GridCraft sobre las mismas funciones de la
//! pestaña (`red::EstadoRed`): crear, abrir (`red.json` o `.red` de REDCAD), revisar, calcular y
//! exportar. Registro: `claude mcp add suite -- suite-electrica.exe mcp`.

use std::io::{BufRead, Write};
use std::path::Path;

use serde_json::{json, Value};

use crate::red::{crear, EstadoRed};

const HERRAMIENTAS: &[(&str, &str, &str)] = &[
    ("red_nueva", "Crea una red nueva desde las plantillas de la suite en `carpeta` (no sobrescribe archivos) y la abre. mt=true: red primaria.",
     r#"{"type":"object","properties":{"carpeta":{"type":"string"},"mt":{"type":"boolean"}},"required":["carpeta"]}"#),
    ("red_abrir", "Abre un red.json o importa un .red de REDCAD (a la carpeta <nombre>_gridcraft junto al original) y la calcula.",
     r#"{"type":"object","properties":{"ruta":{"type":"string"}},"required":["ruta"]}"#),
    ("red_calcular", "Calcula la red abierta (caída de tensión, M.D., pérdidas). detalle=true agrega la fila de cada tramo.",
     r#"{"type":"object","properties":{"detalle":{"type":"boolean"}}}"#),
    ("red_revisar", "Revisión automática del diseño: incoherencias de datos de la red abierta.",
     r#"{"type":"object","properties":{}}"#),
    ("red_exportar", "Exporta la red calculada a `carpeta` (existente): caida_tension.xlsx, plano_red.dxf y red.kml.",
     r#"{"type":"object","properties":{"carpeta":{"type":"string"},"zona_utm":{"type":"string","description":"Por defecto 19S"}},"required":["carpeta"]}"#),
];

fn texto<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    a.get(k).and_then(Value::as_str).ok_or_else(|| format!("falta el argumento `{k}`"))
}

fn calculo(st: &EstadoRed, detalle: bool) -> Result<Value, String> {
    let r = st.resultado.as_ref().ok_or("Abra una red primero (red_abrir o red_nueva)")?;
    let mut v = json!({
        "red": st.red.as_ref().map(|x| x.nombre.clone()),
        "ruta": st.ruta.as_ref().map(|p| p.display().to_string()),
        "cumple": r.alertas.is_empty(),
        "resumen": r.resumen.iter().map(|(k, x)| (k.clone(), json!(x))).collect::<serde_json::Map<_, _>>(),
        "alertas": r.alertas.iter().map(|a| json!({"elemento": a.elemento, "codigo": a.codigo, "exceso": a.exceso, "detalle": a.detalle})).collect::<Vec<_>>(),
        "avisos": r.avisos,
    });
    if detalle {
        v["tramos"] = r.tramos.iter().map(|t| json!({
            "nodo": t.nodo, "padre": t.padre, "longitud_m": t.longitud_m, "formacion": t.formacion,
            "lotes": t.lotes, "p_acum_kw": t.p_acum_kw, "i_a": t.i_a, "dv_acum_v": t.dv_acum_v,
            "dv_pct": t.dv_pct, "perdidas_w": t.perdidas_w, "i_max_a": t.i_max_a,
        })).collect();
    }
    Ok(v)
}

/// Ejecuta una herramienta sobre el estado de la red.
fn ejecutar(st: &mut EstadoRed, nombre: &str, a: &Value) -> Result<Value, String> {
    match nombre {
        "red_nueva" => {
            let json = crear(Path::new(texto(a, "carpeta")?), a.get("mt").and_then(Value::as_bool).unwrap_or(false))?;
            st.abrir(&json)?;
            calculo(st, false)
        }
        "red_abrir" => {
            st.abrir(Path::new(texto(a, "ruta")?))?;
            calculo(st, false)
        }
        "red_calcular" => {
            st.calcular()?;
            calculo(st, a.get("detalle").and_then(Value::as_bool).unwrap_or(false))
        }
        "red_revisar" => Ok(json!(suite_motor::red::revisar(st.red.as_ref().ok_or("Abra una red primero")?))),
        "red_exportar" => {
            let c = Path::new(texto(a, "carpeta")?);
            if !c.is_dir() {
                return Err(format!("la carpeta no existe: {}", c.display()));
            }
            let out = st.exportar(c, a.get("zona_utm").and_then(Value::as_str).unwrap_or("19S"))?;
            Ok(json!(out.iter().map(|p| p.display().to_string()).collect::<Vec<_>>()))
        }
        _ => Err(format!("herramienta desconocida: {nombre}")),
    }
}

/// Responde un mensaje JSON-RPC; `None` para notificaciones (sin `id`).
fn responder(st: &mut EstadoRed, m: &Value) -> Option<Value> {
    let id = m.get("id")?.clone();
    let p = m.get("params").cloned().unwrap_or(Value::Null);
    let r = match m.get("method").and_then(Value::as_str).unwrap_or("") {
        "initialize" => Ok(json!({
            "protocolVersion": p.get("protocolVersion").cloned().unwrap_or(json!("2025-06-18")),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "suite-electrica", "version": env!("CARGO_PKG_VERSION")},
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": HERRAMIENTAS.iter().map(|(n, d, s)| json!({
            "name": n, "description": d, "inputSchema": serde_json::from_str::<Value>(s).expect("esquema"),
        })).collect::<Vec<_>>()})),
        "tools/call" => {
            let n = p.get("name").and_then(Value::as_str).unwrap_or("");
            let a = p.get("arguments").cloned().unwrap_or(json!({}));
            // los errores de la herramienta van en el resultado (isError) para que el agente los lea
            Ok(match ejecutar(st, n, &a) {
                Ok(v) => json!({"content": [{"type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default()}]}),
                Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
            })
        }
        x => Err(json!({"code": -32601, "message": format!("método desconocido: {x}")})),
    };
    Some(match r {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
    })
}

pub fn servir() {
    let mut st = EstadoRed::default();
    let mut out = std::io::stdout().lock();
    for linea in std::io::stdin().lock().lines().map_while(Result::ok) {
        if linea.trim().is_empty() {
            continue;
        }
        // PowerShell 5.1 antepone un BOM al canalizar texto
        let r = match serde_json::from_str::<Value>(linea.trim_start_matches('\u{feff}')) {
            Ok(m) if m.is_object() => responder(&mut st, &m),
            Ok(_) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32600, "message": "se espera un objeto JSON-RPC"}})),
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}})),
        };
        if let Some(r) = r {
            if writeln!(out, "{r}").and_then(|_| out.flush()).is_err() {
                return;
            }
        }
    }
}
