//! Lectura de proyectos de REDCAD (`.red`, versiones `RC0300` y `RC0303`) para importarlos a GridCraft.
//!
//! Formato deducido de archivos de ejemplo (interoperabilidad; ver `docs/FORMATO_ESOLUTIONS.md`):
//!
//! * Tabla de nodos: `i32 n` y `n` registros `[i32 id (creciente), cadena corta etiqueta
//!   (u8 largo + texto), 116 bytes: i32 código, u8 tipo, f64 este, f64 norte, f64 cota, …]`.
//! * Le sigue la tabla de tramos: `i32 m` y `m` registros de 43 bytes
//!   `[i32 id, i32 desde (padre), i32 hasta (hijo), f64 longitud (m), …]`.
//!
//! La posición de la tabla de nodos cambia con la cabecera, así que se busca y se acepta solo si
//! la tabla de tramos que le sigue apunta a nodos existentes. Aún no se leen conductores, cargas
//! ni armados: el importador los deja como datos pendientes.

use std::collections::HashMap;

const COLA_NODO: usize = 116;
const TRAMO: usize = 43;

#[derive(Clone, Debug, PartialEq)]
pub struct NodoRedcad {
    pub id: i32,
    pub etiqueta: String,
    pub este: f64,
    pub norte: f64,
    pub cota: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TramoRedcad {
    pub id: i32,
    pub desde: i32,
    pub hasta: i32,
    pub longitud_m: f64,
}

/// ¿Es un proyecto binario de REDCAD? (cabecera `RC03…`).
pub fn es_redcad(b: &[u8]) -> bool {
    b.starts_with(b"RC03")
}

fn i32_en(b: &[u8], o: usize) -> Option<i32> {
    Some(i32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn f64_en(b: &[u8], o: usize) -> Option<f64> {
    Some(f64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}

fn nodos_en(b: &[u8], o: usize) -> Option<(Vec<NodoRedcad>, usize)> {
    let n = i32_en(b, o)?;
    if !(2..=50_000).contains(&n) {
        return None;
    }
    let (mut out, mut r) = (Vec::with_capacity(n as usize), o + 4);
    for _ in 0..n {
        let id = i32_en(b, r)?;
        let largo = *b.get(r + 4)? as usize;
        let s = r + 5 + largo;
        if id <= out.last().map_or(0, |x: &NodoRedcad| x.id) || s + COLA_NODO > b.len() {
            return None;
        }
        let (este, norte, cota) = (f64_en(b, s + 5)?, f64_en(b, s + 13)?, f64_en(b, s + 21)?);
        if ![este, norte, cota].iter().all(|v| v.is_finite() && v.abs() < 1e8) {
            return None;
        }
        let etiqueta = b[r + 5..s].iter().map(|&c| c as char).collect(); // Latin-1
        out.push(NodoRedcad { id, etiqueta, este, norte, cota });
        r = s + COLA_NODO;
    }
    Some((out, r))
}

fn tramos_en(b: &[u8], o: usize, nodos: &[NodoRedcad]) -> Option<Vec<TramoRedcad>> {
    let m = i32_en(b, o)?;
    if !(1..=50_000).contains(&m) || o + 4 + m as usize * TRAMO > b.len() {
        return None;
    }
    let existe = |id: i32| nodos.binary_search_by_key(&id, |x| x.id).is_ok();
    (0..m as usize)
        .map(|k| {
            let r = o + 4 + k * TRAMO;
            let t = TramoRedcad { id: i32_en(b, r)?, desde: i32_en(b, r + 4)?, hasta: i32_en(b, r + 8)?, longitud_m: f64_en(b, r + 12)? };
            (existe(t.desde) && existe(t.hasta) && t.longitud_m.is_finite()).then_some(t)
        })
        .collect()
}

/// Nodos y tramos de un `.red` de REDCAD.
pub fn leer_redcad(b: &[u8]) -> Result<(Vec<NodoRedcad>, Vec<TramoRedcad>), String> {
    if !es_redcad(b) {
        return Err("no es un archivo de REDCAD (cabecera RC03…)".into());
    }
    for o in 6..b.len().saturating_sub(4) {
        if let Some((nodos, fin)) = nodos_en(b, o) {
            if let Some(tramos) = tramos_en(b, fin, &nodos) {
                return Ok((nodos, tramos));
            }
        }
    }
    Err(format!("versión {} de REDCAD no reconocida: no se hallaron las tablas de nodos y tramos",
        String::from_utf8_lossy(&b[..6.min(b.len())])))
}

/// `nodos.csv` de GridCraft: cada tramo `desde → hasta` de REDCAD pasa a `padre → nodo`.
/// El nombre del nodo es su etiqueta de REDCAD si es única, si no su número. Sin cargas;
/// todos los tramos con `conductor` (dato pendiente: REDCAD guarda el suyo en otra parte).
pub fn nodos_csv(nodos: &[NodoRedcad], tramos: &[TramoRedcad], conductor: &str) -> Result<String, String> {
    let mut usadas: HashMap<&str, usize> = HashMap::new();
    for n in nodos {
        *usadas.entry(n.etiqueta.trim()).or_default() += 1;
    }
    let nombre: HashMap<i32, String> = nodos
        .iter()
        .map(|n| {
            let e = n.etiqueta.trim();
            (n.id, if !e.is_empty() && usadas[e] == 1 && !e.contains([',', '"']) { e.to_string() } else { n.id.to_string() })
        })
        .collect();
    let padre: HashMap<i32, &TramoRedcad> = tramos.iter().map(|t| (t.hasta, t)).collect();
    if padre.len() != tramos.len() {
        return Err("REDCAD: un nodo tiene dos tramos de llegada (la red no es radial)".into());
    }
    let raices = nodos.iter().filter(|n| !padre.contains_key(&n.id)).count();
    if raices != 1 {
        return Err(format!("REDCAD: la red debe tener una sola raíz; hay {raices}"));
    }
    let mut s = String::from(
        "# Importado de REDCAD: geometría y topología. PENDIENTE: conductor real de cada tramo y cargas (lotes, kw_ce, lamparas).\n\
         nodo,padre,longitud_m,conductor,lotes,kw_ce,lamparas,este,norte\n",
    );
    for n in nodos {
        let (p, l, c) = match padre.get(&n.id) {
            Some(t) => (nombre[&t.desde].as_str(), format!("{:.2}", t.longitud_m), conductor),
            None => ("", String::new(), ""),
        };
        s += &format!("{},{p},{l},{c},0,0,0,{:.3},{:.3}\n", nombre[&n.id], n.este, n.norte);
    }
    Ok(s)
}
