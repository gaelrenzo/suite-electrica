//! Lectura de proyectos de REDCAD (`.red`, versiones `RC0300` y `RC0303`) para importarlos a GridCraft.
//!
//! Formato deducido de archivos de ejemplo (interoperabilidad; ver `docs/FORMATO_ESOLUTIONS.md`):
//!
//! * Catálogo de conductores BT en la cabecera: `i32 n` y `n` entradas `[cadena nombre, cadena código,
//!   i32, f64 r, f64 r_ap, f64 k, f64 k_ap, i32 fases, i32 fases_ap, 3 f64 secciones, cadena "Conductor …"]`.
//! * Tabla de nodos: `i32 n` y `n` registros `[i32 id (creciente), cadena corta etiqueta
//!   (u8 largo + texto), 116 bytes: i32 código, u8 tipo, f64 este, f64 norte, f64 cota, …]`.
//! * Le sigue la tabla de tramos: `i32 m` y `m` registros de 43 bytes `[i32 id, i32 desde (padre),
//!   i32 hasta (hijo), f64 longitud (m), …, +20 i32 conductor (índice desde 1; 0 = sin BT), …,
//!   +33 u8 red (0 MT, 1 MT+BT, 2 BT)]`.
//! * Después: suministros (lotes y cargas especiales), retenidas (24 B) y luminarias (32 B), cada
//!   lista con `i32 n` y registros que empiezan con el nodo.
//!
//! La posición de las tablas cambia con la cabecera, así que se buscan y se aceptan solo si las
//! referencias a nodos son válidas. Armados, sistema y parámetros de cálculo aún no se leen.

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
    /// Índice (desde 1) en el catálogo de conductores; 0 = sin conductor BT.
    pub conductor: i32,
    /// 0 = MT, 1 = MT y BT compartida, 2 = BT.
    pub red: u8,
}

/// Conductor BT del catálogo del proyecto (Ω/km; K de caída en V/(A·km)).
#[derive(Clone, Debug, PartialEq)]
pub struct ConductorRedcad {
    pub nombre: String,
    pub r: f64,
    pub r_ap: f64,
    pub k: f64,
    pub k_ap: f64,
    pub fases: i32,
}

/// Cargas de un poste: lotes (servicio particular), kW de cargas especiales y luminarias.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CargaRedcad {
    pub lotes: u32,
    pub kw_ce: f64,
    pub lamparas: u32,
}

#[derive(Clone, Debug)]
pub struct Redcad {
    pub nodos: Vec<NodoRedcad>,
    pub tramos: Vec<TramoRedcad>,
    pub catalogo: Vec<ConductorRedcad>,
    /// `None` si no se hallaron las listas de suministros y luminarias.
    pub cargas: Option<HashMap<i32, CargaRedcad>>,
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

/// Cadena corta (u8 largo + Latin-1) y posición siguiente.
fn cadena(b: &[u8], p: usize) -> Option<(String, usize)> {
    let l = *b.get(p)? as usize;
    Some((b.get(p + 1..p + 1 + l)?.iter().map(|&c| c as char).collect(), p + 1 + l))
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
            let t = TramoRedcad {
                id: i32_en(b, r)?,
                desde: i32_en(b, r + 4)?,
                hasta: i32_en(b, r + 8)?,
                longitud_m: f64_en(b, r + 12)?,
                conductor: i32_en(b, r + 20)?,
                red: b[r + 33],
            };
            (existe(t.desde) && existe(t.hasta) && t.longitud_m.is_finite()).then_some(t)
        })
        .collect()
}

fn catalogo_en(b: &[u8], o: usize) -> Option<Vec<ConductorRedcad>> {
    let n = i32_en(b, o)?;
    if !(1..=1000).contains(&n) {
        return None;
    }
    let (mut p, mut out) = (o + 4, Vec::new());
    for _ in 0..n {
        let (nombre, q) = cadena(b, p)?;
        if nombre.is_empty() || !(1..=4).contains(b.get(q)?) {
            return None;
        }
        let (_, q) = cadena(b, q)?;
        let c = ConductorRedcad {
            nombre,
            r: f64_en(b, q + 4)?,
            r_ap: f64_en(b, q + 12)?,
            k: f64_en(b, q + 20)?,
            k_ap: f64_en(b, q + 28)?,
            fases: i32_en(b, q + 36)?,
        };
        let (desc, q) = cadena(b, q + 68)?;
        if !desc.starts_with("Conductor") {
            return None;
        }
        out.push(c);
        p = q;
    }
    Some(out)
}

/// Lista `i32 n` + `n` registros de `tam` bytes que empiezan con un nodo existente: (nodos, fin).
fn lista_en(b: &[u8], p: usize, existe: &dyn Fn(i32) -> bool, tam: usize) -> Option<(Vec<i32>, usize)> {
    let n = i32_en(b, p)?;
    if !(0..=100_000).contains(&n) || p + 4 + n as usize * tam > b.len() {
        return None;
    }
    let v: Vec<i32> = (0..n as usize).map(|i| i32_en(b, p + 4 + i * tam)).collect::<Option<_>>()?;
    v.iter().all(|&x| existe(x)).then_some((v, p + 4 + n as usize * tam))
}

/// Suministros `(nodo, kW)` (`x` e `y`: bytes antes de la distancia de acometida y tras el nombre).
fn suministros_en(b: &[u8], o: usize, existe: &dyn Fn(i32) -> bool, x: usize, y: usize) -> Option<(Vec<(i32, f64)>, usize)> {
    let n = i32_en(b, o)?;
    if !(1..=100_000).contains(&n) {
        return None;
    }
    let (mut p, mut out) = (o + 4, Vec::new());
    for _ in 0..n {
        let nodo = i32_en(b, p)?;
        let (ang, kw, dist) = (f64_en(b, p + 4)?, f64_en(b, p + 12)?, f64_en(b, p + 20 + x)?);
        if !existe(nodo) || !(ang.abs() < 7.0 && (0.0..1e4).contains(&kw) && (0.0..1e4).contains(&dist)) {
            return None;
        }
        out.push((nodo, kw));
        p += 29 + x + *b.get(p + 28 + x)? as usize + y;
    }
    Some((out, p))
}

fn cargas_en(b: &[u8], desde: usize, nodos: &[NodoRedcad]) -> Option<HashMap<i32, CargaRedcad>> {
    let existe = |id: i32| nodos.binary_search_by_key(&id, |x| x.id).is_ok();
    let capas: &[(usize, usize)] = match &b[..6] {
        b"RC0300" => &[(17, 41)],
        b"RC0303" => &[(14, 49)],
        _ => &[(17, 41), (14, 49)],
    };
    // ponytail: se elige la cadena con más suministros (listas vacías dan falsos positivos);
    // si una versión nueva rompe esto, leer la cabecera del bloque en vez de buscar.
    let mut mejor: Option<(Vec<(i32, f64)>, Vec<i32>)> = None;
    for &(x, y) in capas {
        for o in desde..b.len().saturating_sub(4) {
            let Some((s, p)) = suministros_en(b, o, &existe, x, y) else { continue };
            let Some((_, p)) = lista_en(b, p, &existe, 24) else { continue };
            let Some((lum, _)) = lista_en(b, p, &existe, 32) else { continue };
            if mejor.as_ref().is_none_or(|m| s.len() > m.0.len()) {
                mejor = Some((s, lum));
            }
        }
    }
    let (sum, lum) = mejor?;
    let mut c: HashMap<i32, CargaRedcad> = HashMap::new();
    for (nodo, kw) in sum {
        let e = c.entry(nodo).or_default();
        if kw > 0.0 { e.kw_ce += kw } else { e.lotes += 1 }
    }
    for nodo in lum {
        c.entry(nodo).or_default().lamparas += 1;
    }
    Some(c)
}

/// Nodos, tramos, catálogo de conductores y cargas de un `.red` de REDCAD.
pub fn leer_redcad(b: &[u8]) -> Result<Redcad, String> {
    if !es_redcad(b) {
        return Err("no es un archivo de REDCAD (cabecera RC03…)".into());
    }
    for o in 6..b.len().saturating_sub(4) {
        if let Some((nodos, fin)) = nodos_en(b, o) {
            if let Some(tramos) = tramos_en(b, fin, &nodos) {
                let catalogo = (6..o.saturating_sub(4)).find_map(|p| catalogo_en(b, p)).unwrap_or_default();
                let cargas = cargas_en(b, fin + 4 + tramos.len() * TRAMO, &nodos);
                return Ok(Redcad { nodos, tramos, catalogo, cargas });
            }
        }
    }
    Err(format!("versión {} de REDCAD no reconocida: no se hallaron las tablas de nodos y tramos",
        String::from_utf8_lossy(&b[..6.min(b.len())])))
}

/// Tramos de cada red BT (una por subestación), en el orden del archivo. Un tramo es BT si tiene
/// conductor BT y no es solo MT; si el archivo no lo indica en ningún tramo, todo es una sola red.
pub fn redes_bt(tramos: &[TramoRedcad]) -> Vec<Vec<TramoRedcad>> {
    let mut bt: Vec<&TramoRedcad> = tramos.iter().filter(|t| t.conductor > 0 && t.red >= 1).collect();
    if bt.is_empty() {
        bt = tramos.iter().collect();
    }
    let llega: HashMap<i32, i32> = bt.iter().map(|t| (t.hasta, t.desde)).collect();
    let raiz = |mut n: i32| {
        while let Some(&p) = llega.get(&n) {
            n = p;
        }
        n
    };
    let mut orden: Vec<i32> = Vec::new();
    let mut grupos: HashMap<i32, Vec<TramoRedcad>> = HashMap::new();
    for t in bt {
        let r = raiz(t.hasta);
        if !grupos.contains_key(&r) {
            orden.push(r);
        }
        grupos.entry(r).or_default().push(t.clone());
    }
    orden.into_iter().map(|r| grupos.remove(&r).unwrap()).collect()
}

/// Campo CSV: entre comillas si lleva coma o comillas.
fn campo(s: &str) -> String {
    if s.contains([',', '"']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

/// `nodos.csv` de GridCraft con los nodos que tocan `tramos` (cada `desde → hasta` pasa a
/// `padre → nodo`). El nombre del nodo es su etiqueta de REDCAD si es única, si no su número.
/// El conductor sale del catálogo del proyecto; si falta, se usa `conductor` (PENDIENTE).
pub fn nodos_csv(r: &Redcad, tramos: &[TramoRedcad], conductor: &str) -> Result<String, String> {
    let mut usadas: HashMap<&str, usize> = HashMap::new();
    for n in &r.nodos {
        *usadas.entry(n.etiqueta.trim()).or_default() += 1;
    }
    let nombre: HashMap<i32, String> = r
        .nodos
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
    let usa = |id: i32| padre.contains_key(&id) || tramos.iter().any(|t| t.desde == id);
    let raices = r.nodos.iter().filter(|n| usa(n.id) && !padre.contains_key(&n.id)).count();
    if raices != 1 {
        return Err(format!("REDCAD: la red debe tener una sola raíz; hay {raices}"));
    }
    let del_catalogo = |t: &TramoRedcad| (t.conductor > 0).then(|| r.catalogo.get(t.conductor as usize - 1)).flatten();
    let ok = tramos.iter().all(|t| del_catalogo(t).is_some());
    let mut s = format!(
        "# Importado de REDCAD: geometría y topología; conductores {}; cargas {}.\n\
         nodo,padre,longitud_m,conductor,lotes,kw_ce,lamparas,este,norte\n",
        if ok { "del proyecto" } else { "PENDIENTE" },
        if r.cargas.is_some() { "del proyecto" } else { "PENDIENTE (lotes, kw_ce, lamparas)" },
    );
    for n in r.nodos.iter().filter(|n| usa(n.id)) {
        let (p, l, c) = match padre.get(&n.id) {
            Some(t) => (nombre[&t.desde].as_str(), format!("{:.2}", t.longitud_m), campo(del_catalogo(t).map_or(conductor, |c| &c.nombre))),
            None => ("", String::new(), String::new()),
        };
        let k = r.cargas.as_ref().and_then(|m| m.get(&n.id)).copied().unwrap_or_default();
        s += &format!("{},{p},{l},{c},{},{},{},{:.3},{:.3}\n", nombre[&n.id], k.lotes, k.kw_ce, k.lamparas, n.este, n.norte);
    }
    Ok(s)
}

/// `conductores_bt.csv` con los conductores del catálogo que usan `tramos`.
pub fn conductores_csv(r: &Redcad, tramos: &[TramoRedcad], origen: &str) -> Option<String> {
    let mut usados: Vec<usize> = tramos.iter().filter(|t| t.conductor > 0 && (t.conductor as usize) <= r.catalogo.len())
        .map(|t| t.conductor as usize).collect();
    usados.sort();
    usados.dedup();
    if usados.is_empty() {
        return None;
    }
    let mut s = format!(
        "# Importado de REDCAD ({origen}): R, K y fases tal como los guarda el proyecto. \
         Verificar contra la ficha del fabricante o la norma DGE.\n\
         formacion,k_ohm_km,r_ohm_km,x_ohm_km,k_ap_ohm_km,r_ap_ohm_km,corriente_max_A,fases,fuente\n"
    );
    for i in usados {
        let c = &r.catalogo[i - 1];
        let (ka, ra) = if c.k_ap > 0.0 { (c.k_ap.to_string(), c.r_ap.to_string()) } else { Default::default() };
        s += &format!("{},{},{},,{ka},{ra},,{},{}\n", campo(&c.nombre), c.k, c.r, c.fases, campo(&format!("REDCAD {origen}")));
    }
    Some(s)
}
