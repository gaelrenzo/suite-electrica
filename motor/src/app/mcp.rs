//! Servidor MCP (Model Context Protocol) por stdio para agentes IA: `suite-electrica mcp`.
//!
//! JSON-RPC 2.0, un mensaje por línea. Usa las mismas funciones que las pestañas de la app:
//! GridCraft (`red::EstadoRed`: abrir/importar `.red`, editar postes, calcular, exportar),
//! LineCraft (`Documento` `.sel`: calcular y exportar) y PresuCraft (presupuesto.json).
//! Registro: `claude mcp add suite -- suite-electrica.exe mcp`.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use suite_motor::documento::{Calculo, Documento};
use suite_motor::presupuesto::{self, ResultadoPresupuesto};
use suite_motor::salidas::{escribir_excel, tablas_presupuesto};

use crate::otros::{ModuloJson, Tipo};
use crate::red::{ajustar_longitudes, crear, EstadoRed};

const SIN_ARGS: &str = r#"{"type":"object","properties":{}}"#;
const CARPETA: &str = r#"{"type":"object","properties":{"carpeta":{"type":"string"}},"required":["carpeta"]}"#;
const RUTA: &str = r#"{"type":"object","properties":{"ruta":{"type":"string"}},"required":["ruta"]}"#;
const DETALLE: &str = r#"{"type":"object","properties":{"detalle":{"type":"boolean"}}}"#;

const HERRAMIENTAS: &[(&str, &str, &str)] = &[
    // GridCraft
    ("red_nueva", "GridCraft: crea una red desde las plantillas de la suite en `carpeta` (no sobrescribe) y la abre. mt=true: red primaria.",
     r#"{"type":"object","properties":{"carpeta":{"type":"string"},"mt":{"type":"boolean"}},"required":["carpeta"]}"#),
    ("red_abrir", "GridCraft: abre un red.json o importa un .red de REDCAD (a <nombre>_gridcraft junto al original) y la calcula.", RUTA),
    ("red_nodos", "GridCraft: lista los postes de la red abierta (nodo, padre, vano, conductor, cargas, coordenadas, armado).", SIN_ARGS),
    ("red_poste_agregar", "GridCraft: agrega un poste en (este, norte) colgado de `padre` (por defecto la SED); el vano se mide en planta.",
     r#"{"type":"object","properties":{"padre":{"type":"string"},"este":{"type":"number"},"norte":{"type":"number"}},"required":["este","norte"]}"#),
    ("red_nodo_editar", "GridCraft: cambia datos de un poste. Mover (este/norte) recalcula sus vanos.",
     r#"{"type":"object","properties":{"nodo":{"type":"string"},"longitud_m":{"type":"number"},"conductor":{"type":"string"},"lotes":{"type":"number"},"kw_ce":{"type":"number"},"lamparas":{"type":"number"},"este":{"type":"number"},"norte":{"type":"number"},"armado":{"type":"string"},"soporte":{"type":"string"},"pat":{"type":"string"},"retenida":{"type":"string"}},"required":["nodo"]}"#),
    ("red_poste_eliminar", "GridCraft: elimina un poste sin derivaciones.",
     r#"{"type":"object","properties":{"nodo":{"type":"string"}},"required":["nodo"]}"#),
    ("red_guardar", "GridCraft: guarda la red abierta en su red.json y CSV.", SIN_ARGS),
    ("red_calcular", "GridCraft: calcula la red (caída de tensión, M.D., pérdidas). detalle=true agrega cada tramo.", DETALLE),
    ("red_revisar", "GridCraft: revisión automática del diseño (incoherencias de datos).", SIN_ARGS),
    ("red_exportar", "GridCraft: recalcula y exporta a `carpeta` (existente): caida_tension.xlsx, plano_red.dxf, red.kml.",
     r#"{"type":"object","properties":{"carpeta":{"type":"string"},"zona_utm":{"type":"string","description":"Por defecto 19S"}},"required":["carpeta"]}"#),
    // LineCraft
    ("linea_abrir", "LineCraft: abre un proyecto .sel de la suite y calcula la línea.", RUTA),
    ("linea_calcular", "LineCraft: calcula la línea abierta (sin estructuras, las ubica). detalle=true agrega estructuras y vanos.", DETALLE),
    ("linea_exportar", "LineCraft: exporta a `carpeta` (existente): perfil_linea.dxf, planilla_estructuras.xlsx, memoria_calculo.pdf.", CARPETA),
    // PresuCraft
    ("presu_nuevo", "PresuCraft: crea un presupuesto desde las plantillas en `carpeta` (no sobrescribe) y lo calcula.", CARPETA),
    ("presu_abrir", "PresuCraft: abre un presupuesto.json y lo calcula.", RUTA),
    ("presu_calcular", "PresuCraft: recalcula el presupuesto abierto (relee sus CSV).", SIN_ARGS),
    ("presu_exportar", "PresuCraft: exporta presupuesto.xlsx a `carpeta` (existente).", CARPETA),
];

#[derive(Default)]
struct Sesion {
    red: EstadoRed,
    linea: Option<(Documento, Option<Calculo>)>,
    presu: Option<(PathBuf, ResultadoPresupuesto)>,
}

fn texto<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    a.get(k).and_then(Value::as_str).ok_or_else(|| format!("falta el argumento `{k}`"))
}

fn numero(a: &Value, k: &str) -> Result<f64, String> {
    a.get(k).and_then(Value::as_f64).ok_or_else(|| format!("falta el argumento numérico `{k}`"))
}

fn carpeta(a: &Value) -> Result<&Path, String> {
    let c = Path::new(texto(a, "carpeta")?);
    if c.is_dir() {
        Ok(c)
    } else {
        Err(format!("la carpeta no existe: {}", c.display()))
    }
}

fn detalle(a: &Value) -> bool {
    a.get("detalle").and_then(Value::as_bool).unwrap_or(false)
}

fn rutas(v: Vec<PathBuf>) -> Value {
    json!(v.iter().map(|p| p.display().to_string()).collect::<Vec<_>>())
}

fn indice(st: &EstadoRed, nodo: &str) -> Result<usize, String> {
    let rd = st.red.as_ref().ok_or("Abra una red primero (red_abrir o red_nueva)")?;
    rd.nodos.iter().position(|n| n.nodo == nodo).ok_or_else(|| format!("no existe el poste `{nodo}`"))
}

fn calculo_red(st: &mut EstadoRed, detalle: bool) -> Result<Value, String> {
    st.calcular()?;
    let r = st.resultado.as_ref().ok_or("sin resultado")?;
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

fn nodos(st: &EstadoRed) -> Result<Value, String> {
    let rd = st.red.as_ref().ok_or("Abra una red primero (red_abrir o red_nueva)")?;
    Ok(rd.nodos.iter().map(|n| json!({
        "nodo": n.nodo, "padre": n.padre, "longitud_m": n.longitud_m, "conductor": n.conductor,
        "lotes": n.lotes, "kw_ce": n.kw_ce, "lamparas": n.lamparas, "este": n.este, "norte": n.norte,
        "armado": n.estructura.armado, "soporte": n.estructura.soporte, "pat": n.estructura.pat, "retenida": n.estructura.retenida,
    })).collect())
}

fn editar_nodo(st: &mut EstadoRed, a: &Value) -> Result<Value, String> {
    let i = indice(st, texto(a, "nodo")?)?;
    let campos = a.as_object().ok_or("argumentos inválidos")?;
    if let Some(k) = campos.keys().find(|k| !["nodo", "longitud_m", "conductor", "lotes", "kw_ce", "lamparas", "este", "norte", "armado", "soporte", "pat", "retenida"].contains(&k.as_str())) {
        return Err(format!("campo desconocido `{k}`"));
    }
    let rd = st.editar().ok_or("No hay red")?;
    let n = &mut rd.nodos[i];
    for (k, v) in campos {
        let num = || v.as_f64().ok_or_else(|| format!("`{k}` debe ser un número"));
        let txt = || v.as_str().map(str::to_string).ok_or_else(|| format!("`{k}` debe ser texto"));
        match k.as_str() {
            "longitud_m" => n.longitud_m = num()?,
            "lotes" => n.lotes = num()?,
            "kw_ce" => n.kw_ce = num()?,
            "lamparas" => n.lamparas = num()?,
            "este" => n.este = Some(num()?),
            "norte" => n.norte = Some(num()?),
            "conductor" => n.conductor = txt()?,
            "armado" => n.estructura.armado = txt()?,
            "soporte" => n.estructura.soporte = txt()?,
            "pat" => n.estructura.pat = txt()?,
            "retenida" => n.estructura.retenida = txt()?,
            _ => {}
        }
    }
    if campos.contains_key("este") || campos.contains_key("norte") {
        ajustar_longitudes(rd, i);
    }
    Ok(nodos(st)?[i].clone())
}

fn linea<'a>(s: &'a mut Sesion) -> Result<&'a mut (Documento, Option<Calculo>), String> {
    s.linea.as_mut().ok_or_else(|| "Abra una línea primero (linea_abrir)".to_string())
}

fn calculo_linea(s: &mut Sesion, detalle: bool) -> Result<Value, String> {
    let (doc, calc) = linea(s)?;
    let c = calc.insert(doc.calcular()?);
    let r = &c.resultado;
    let mut v = json!({
        "linea": doc.nombre,
        "cumple": c.cumple(),
        "estructuras": r.estructuras.len(),
        "vanos": r.vanos.len(),
        "despeje_min_m": r.vanos.iter().map(|x| x.despeje).fold(f64::INFINITY, f64::min),
        "vano_max_m": r.vanos.iter().map(|x| x.longitud).fold(0.0, f64::max),
        "alertas": c.alertas.iter().map(|a| json!({"elemento": a.elemento, "codigo": a.codigo, "exceso": a.exceso, "detalle": a.detalle})).collect::<Vec<_>>(),
        "avisos": r.avisos,
    });
    if detalle {
        v["detalle_estructuras"] = r.estructuras.iter().map(|e| json!({
            "numero": e.numero, "progresiva": e.progresiva, "este": e.este, "norte": e.norte,
            "cota_terreno": e.cota_terreno, "tipo": format!("{:?}", e.tipo), "angulo": e.angulo,
            "armado": e.armado, "poste": e.poste,
        })).collect();
        v["detalle_vanos"] = r.vanos.iter().map(|x| json!({
            "desde": x.a, "longitud_m": x.longitud, "desnivel_m": x.desnivel, "despeje_m": x.despeje,
            "flecha_medio_m": x.flecha_medio, "cumple": x.cumple,
        })).collect();
    }
    Ok(v)
}

fn calculo_presu(s: &mut Sesion, ruta: PathBuf) -> Result<Value, String> {
    let p = presupuesto::cargar(&ruta)?;
    let r = presupuesto::calcular(&p)?;
    let v = json!({
        "ruta": ruta.display().to_string(),
        "moneda": p.moneda,
        "resumen": r.resumen.iter().map(|f| json!({
            "rubro": f.rubro, "suministro": f.suministro, "montaje": f.montaje, "transporte": f.transporte,
            "costo_directo": f.costo_directo, "gastos_generales": f.gastos_generales, "utilidad": f.utilidad,
            "subtotal": f.subtotal, "igv": f.igv, "total": f.total,
        })).collect::<Vec<_>>(),
        "avisos": r.avisos,
    });
    s.presu = Some((ruta, r));
    Ok(v)
}

/// Ejecuta una herramienta sobre el estado de la sesión.
fn ejecutar(s: &mut Sesion, nombre: &str, a: &Value) -> Result<Value, String> {
    let st = &mut s.red;
    match nombre {
        "red_nueva" => {
            let json = crear(Path::new(texto(a, "carpeta")?), a.get("mt").and_then(Value::as_bool).unwrap_or(false))?;
            st.abrir(&json)?;
            calculo_red(st, false)
        }
        "red_abrir" => {
            st.abrir(Path::new(texto(a, "ruta")?))?;
            calculo_red(st, false)
        }
        "red_nodos" => nodos(st),
        "red_poste_agregar" => {
            let padre = a.get("padre").and_then(Value::as_str).map(|p| indice(st, p)).transpose()?;
            let i = st.agregar_poste(padre, [numero(a, "este")?, numero(a, "norte")?])?;
            Ok(nodos(st)?[i].clone())
        }
        "red_nodo_editar" => editar_nodo(st, a),
        "red_poste_eliminar" => {
            let i = indice(st, texto(a, "nodo")?)?;
            st.eliminar_poste(i)?;
            Ok(json!("eliminado"))
        }
        "red_guardar" => Ok(json!(st.guardar()?.display().to_string())),
        "red_calcular" => calculo_red(st, detalle(a)),
        "red_revisar" => Ok(json!(suite_motor::red::revisar(st.red.as_ref().ok_or("Abra una red primero")?))),
        "red_exportar" => {
            let c = carpeta(a)?;
            st.calcular()?; // lo editado por el agente entra al plano
            Ok(rutas(st.exportar(c, a.get("zona_utm").and_then(Value::as_str).unwrap_or("19S"))?))
        }
        "linea_abrir" => {
            s.linea = Some((Documento::abrir(Path::new(texto(a, "ruta")?))?, None));
            calculo_linea(s, false)
        }
        "linea_calcular" => calculo_linea(s, detalle(a)),
        "linea_exportar" => {
            let c = carpeta(a)?;
            let (doc, calc) = linea(s)?;
            let calc = match calc {
                Some(x) => x,
                None => calc.insert(doc.calcular()?),
            };
            Ok(rutas(crate::linea::exportar_en(doc, calc, c)?))
        }
        "presu_nuevo" => {
            let ruta = ModuloJson::nuevo(Tipo::Presu).crear(Path::new(texto(a, "carpeta")?))?;
            calculo_presu(s, ruta)
        }
        "presu_abrir" => calculo_presu(s, PathBuf::from(texto(a, "ruta")?)),
        "presu_calcular" => {
            let ruta = s.presu.as_ref().ok_or("Abra un presupuesto primero (presu_abrir o presu_nuevo)")?.0.clone();
            calculo_presu(s, ruta)
        }
        "presu_exportar" => {
            let c = carpeta(a)?;
            let r = &s.presu.as_ref().ok_or("Abra un presupuesto primero (presu_abrir o presu_nuevo)")?.1;
            Ok(rutas(vec![escribir_excel(&c.join("presupuesto.xlsx"), &tablas_presupuesto(r))?]))
        }
        _ => Err(format!("herramienta desconocida: {nombre}")),
    }
}

/// Responde un mensaje JSON-RPC; `None` para notificaciones (sin `id`).
fn responder(s: &mut Sesion, m: &Value) -> Option<Value> {
    let id = m.get("id")?.clone();
    let p = m.get("params").cloned().unwrap_or(Value::Null);
    let r = match m.get("method").and_then(Value::as_str).unwrap_or("") {
        "initialize" => Ok(json!({
            "protocolVersion": p.get("protocolVersion").cloned().unwrap_or(json!("2025-06-18")),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "suite-electrica", "version": env!("CARGO_PKG_VERSION")},
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": HERRAMIENTAS.iter().map(|(n, d, e)| json!({
            "name": n, "description": d, "inputSchema": serde_json::from_str::<Value>(e).expect("esquema"),
        })).collect::<Vec<_>>()})),
        "tools/call" => {
            let n = p.get("name").and_then(Value::as_str).unwrap_or("");
            let a = p.get("arguments").cloned().unwrap_or(json!({}));
            // los errores de la herramienta van en el resultado (isError) para que el agente los lea
            Ok(match ejecutar(s, n, &a) {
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
    let mut s = Sesion::default();
    let mut out = std::io::stdout().lock();
    for linea in std::io::stdin().lock().lines().map_while(Result::ok) {
        if linea.trim().is_empty() {
            continue;
        }
        // PowerShell 5.1 antepone un BOM al canalizar texto
        let r = match serde_json::from_str::<Value>(linea.trim_start_matches('\u{feff}')) {
            Ok(m) if m.is_object() => responder(&mut s, &m),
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
