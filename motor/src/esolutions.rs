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
//! * Entre los tramos y los suministros: alimentadores y subestaciones (nodo y transformador, índice
//!   desde 1 en el catálogo de transformadores de la cabecera).
//! * Después: suministros (lotes y cargas especiales), retenidas (24 B) y luminarias (32 B), cada
//!   lista con `i32 n` y registros que empiezan con el nodo.
//! * Parámetros de cálculo en la cabecera (`f64` en posiciones fijas).
//!
//! La posición de las tablas cambia con la cabecera, así que se buscan y se aceptan solo si las
//! referencias a nodos son válidas. Los armados aún no se leen.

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
    /// 2 = BT (0 y 1: MT).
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

/// Transformador del catálogo del proyecto (`kv_bt`: tensión fase-fase del secundario).
#[derive(Clone, Debug, PartialEq)]
pub struct TrafoRedcad {
    pub nombre: String,
    pub kva: f64,
    pub fases: i32,
    pub kv_bt: f64,
}

/// Parámetros de cálculo del proyecto (cabecera).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParametrosRedcad {
    pub calificacion_kw_lote: f64,
    pub kw_lampara: f64,
    pub fs_sp: f64,
    pub fp_sp: f64,
    pub fp_ap: f64,
    pub factor_carga: f64,
}

#[derive(Clone, Debug)]
pub struct Redcad {
    pub nodos: Vec<NodoRedcad>,
    pub tramos: Vec<TramoRedcad>,
    pub catalogo: Vec<ConductorRedcad>,
    /// `None` si no se hallaron las listas de suministros y luminarias.
    pub cargas: Option<HashMap<i32, CargaRedcad>>,
    /// Subestaciones `(nodo, transformador)` en el orden de REDCAD (S.E. N° 01, 02…).
    pub seds: Vec<(i32, Option<TrafoRedcad>)>,
    pub parametros: Option<ParametrosRedcad>,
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
        // carga especial = con nombre (RC0306 guarda 0,4 kW también en los lotes, que no tienen nombre)
        let largo = *b.get(p + 28 + x)? as usize;
        out.push((nodo, if largo > 0 { kw } else { 0.0 }));
        p += 29 + x + largo + y;
    }
    Some((out, p))
}

/// Cargas por nodo e inicio de la lista de suministros.
fn cargas_en(b: &[u8], desde: usize, nodos: &[NodoRedcad]) -> Option<(HashMap<i32, CargaRedcad>, usize)> {
    let existe = |id: i32| nodos.binary_search_by_key(&id, |x| x.id).is_ok();
    let capas: &[(usize, usize)] = match &b[..6] {
        b"RC0300" => &[(17, 41)],
        b"RC0303" | b"RC0306" => &[(14, 49)],
        _ => &[(17, 41), (14, 49)],
    };
    // ponytail: se elige la cadena con más suministros (listas vacías dan falsos positivos);
    // si una versión nueva rompe esto, leer la cabecera del bloque en vez de buscar.
    let mut mejor: Option<(Vec<(i32, f64)>, Vec<i32>, usize)> = None;
    for &(x, y) in capas {
        for o in desde..b.len().saturating_sub(4) {
            let Some((s, p)) = suministros_en(b, o, &existe, x, y) else { continue };
            let Some((_, p)) = lista_en(b, p, &existe, 24) else { continue };
            let Some((lum, _)) = lista_en(b, p, &existe, 32) else { continue };
            if mejor.as_ref().is_none_or(|m| s.len() > m.0.len()) {
                mejor = Some((s, lum, o));
            }
        }
    }
    let (sum, lum, ini) = mejor?;
    let mut c: HashMap<i32, CargaRedcad> = HashMap::new();
    for (nodo, kw) in sum {
        let e = c.entry(nodo).or_default();
        if kw > 0.0 { e.kw_ce += kw } else { e.lotes += 1 }
    }
    for nodo in lum {
        c.entry(nodo).or_default().lamparas += 1;
    }
    Some((c, ini))
}

/// Como `str.isprintable()` de Python para Latin-1.
fn imprimible(s: &str) -> bool {
    s.chars().all(|c| c >= ' ' && !('\u{7f}'..='\u{a0}').contains(&c) && c != '\u{ad}')
}

/// Catálogo de transformadores: `i32 n` y entradas `[cadena nombre, i32, f64 kVA, i32 fases, i32, i32,
/// f64 kV MT, f64 kV BT, f64, 3 cadenas]`.
fn transformadores_en(b: &[u8], o: usize) -> Option<Vec<TrafoRedcad>> {
    let n = i32_en(b, o)?;
    if !(1..=1000).contains(&n) {
        return None;
    }
    let (mut p, mut out) = (o + 4, Vec::new());
    for _ in 0..n {
        let (nombre, q) = cadena(b, p)?;
        if nombre.is_empty() || !imprimible(&nombre) || q + 48 > b.len() {
            return None;
        }
        let (kva, fases, kv_mt, kv_bt) = (f64_en(b, q + 4)?, i32_en(b, q + 12)?, f64_en(b, q + 24)?, f64_en(b, q + 32)?);
        if !((0.5..1e5).contains(&kva) && (1..=3).contains(&fases) && (1.0..1000.0).contains(&kv_mt) && (0.1..100.0).contains(&kv_bt)) {
            return None;
        }
        p = q + 48;
        for _ in 0..3 {
            p = cadena(b, p)?.1;
        }
        out.push(TrafoRedcad { nombre, kva, fases, kv_bt });
    }
    Some(out)
}

/// Lista de subestaciones en `o`: `([(nodo, transformador desde 1)], fin)`. Registro: i32 nodo, i32 n.º,
/// u8, i32 circuitos y por cada uno `[i32, i32 k, k × i32]`, i32 m y m × `[i32, f64]`, f64,
/// i32 transformador, 2 f64.
fn seds_en(b: &[u8], o: usize, existe: &dyn Fn(i32) -> bool, ntr: usize) -> Option<(Vec<(i32, usize)>, usize)> {
    let n = i32_en(b, o)?;
    if !(1..=1000).contains(&n) {
        return None;
    }
    let (mut p, mut out) = (o + 4, Vec::new());
    for _ in 0..n {
        let (nodo, nc) = (i32_en(b, p)?, i32_en(b, p + 9)?);
        if !existe(nodo) || !(0..=50).contains(&nc) {
            return None;
        }
        p += 13;
        for _ in 0..nc {
            let k = i32_en(b, p + 4)?;
            if !(0..=50).contains(&k) {
                return None;
            }
            p += 8 + 4 * k as usize;
        }
        let m = i32_en(b, p)?;
        if !(0..=200).contains(&m) {
            return None;
        }
        p += 4 + 12 * m as usize;
        let tr = i32_en(b, p + 8)?;
        if tr < 1 || tr as usize > ntr {
            return None;
        }
        out.push((nodo, tr as usize));
        p += 28;
    }
    Some((out, p))
}

/// Parámetros de la cabecera (`f64` en +27, +35, +44, +68, +76, +92), si son razonables.
fn parametros_en(b: &[u8]) -> Option<ParametrosRedcad> {
    let v = |o| f64_en(b, o).filter(|_| b.len() >= 100);
    let p = ParametrosRedcad {
        calificacion_kw_lote: v(27)?,
        kw_lampara: v(35)?,
        fs_sp: v(44)?,
        fp_sp: v(68)?,
        fp_ap: v(76)?,
        factor_carga: v(92)?,
    };
    let en = |x: f64, a: f64, z: f64| x > a && x <= z;
    (p.calificacion_kw_lote > 0.0 && p.calificacion_kw_lote < 20.0 && (0.0..1.0).contains(&p.kw_lampara)
        && en(p.fs_sp, 0.0, 1.0) && en(p.fp_sp, 0.0, 1.0) && en(p.fp_ap, 0.0, 1.0) && (0.0..=1.0).contains(&p.factor_carga))
        .then_some(p)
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
                let fin_t = fin + 4 + tramos.len() * TRAMO;
                let (cargas, ini) = cargas_en(b, fin_t, &nodos).map_or((None, None), |(c, i)| (Some(c), Some(i)));
                let trafos = (6..o.saturating_sub(4)).find_map(|p| transformadores_en(b, p)).unwrap_or_default();
                let existe = |id: i32| nodos.binary_search_by_key(&id, |x| x.id).is_ok();
                let ntr = if trafos.is_empty() { 10_000 } else { trafos.len() };
                // la lista de subestaciones termina donde empiezan los suministros
                let seds = ini.and_then(|ini| (fin_t..ini).find_map(|q| seds_en(b, q, &existe, ntr).filter(|r| r.1 == ini)))
                    .map_or(Vec::new(), |(v, _)| v.into_iter().map(|(n, i)| (n, trafos.get(i - 1).cloned())).collect());
                return Ok(Redcad { nodos, tramos, catalogo, cargas, seds, parametros: parametros_en(b) });
            }
        }
    }
    Err(format!("versión {} de REDCAD no reconocida: no se hallaron las tablas de nodos y tramos",
        String::from_utf8_lossy(&b[..6.min(b.len())])))
}

/// Los mismos tramos con `desde → hasta` saliendo de `raiz` (la subestación).
fn orientar(tramos: &[TramoRedcad], raiz: i32) -> Vec<TramoRedcad> {
    let mut vecinos: HashMap<i32, Vec<i32>> = HashMap::new();
    for t in tramos {
        vecinos.entry(t.desde).or_default().push(t.hasta);
        vecinos.entry(t.hasta).or_default().push(t.desde);
    }
    let (mut padre, mut cola) = (HashMap::from([(raiz, raiz)]), vec![raiz]);
    let mut i = 0;
    while let Some(&n) = cola.get(i) {
        for &v in vecinos.get(&n).into_iter().flatten() {
            if !padre.contains_key(&v) {
                padre.insert(v, n);
                cola.push(v);
            }
        }
        i += 1;
    }
    tramos.iter().map(|t| {
        if padre.get(&t.hasta) == Some(&t.desde) { t.clone() } else { TramoRedcad { desde: t.hasta, hasta: t.desde, ..t.clone() } }
    }).collect()
}

/// `[(n.º de SED desde 0, tramos)]`: una red BT por subestación, en el orden de `seds` y con los tramos
/// orientados desde ella; luego las redes sin subestación conocida, en el orden del archivo. Un tramo
/// es BT si tiene conductor BT y marca de red 2; si ningún tramo lo indica, todo es una sola red.
pub fn redes_bt(tramos: &[TramoRedcad], seds: &[(i32, Option<TrafoRedcad>)]) -> Vec<(Option<usize>, Vec<TramoRedcad>)> {
    let mut bt: Vec<&TramoRedcad> = tramos.iter().filter(|t| t.conductor > 0 && t.red == 2).collect();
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
    let mut redes: Vec<Vec<TramoRedcad>> = orden.into_iter().map(|r| grupos.remove(&r).unwrap()).collect();
    let mut out = Vec::new();
    for (i, (nodo, _)) in seds.iter().enumerate() {
        if let Some(k) = redes.iter().position(|r| r.iter().any(|t| t.desde == *nodo || t.hasta == *nodo)) {
            out.push((Some(i), orientar(&redes.remove(k), *nodo)));
        }
    }
    out.extend(redes.into_iter().map(|r| (None, r)));
    out
}

/// `red.json` de una red importada: plantilla `cfg` + parámetros del proyecto y de su subestación
/// (`sed`). `primera_fila`: comentario inicial de su `nodos.csv`.
pub fn configurar(cfg: &mut serde_json::Value, r: &Redcad, sed: Option<usize>, origen: &str, primera_fila: &str) {
    let detalle = primera_fila.trim_start_matches("# Importado de REDCAD: ");
    let pendiente = if primera_fila.contains("PENDIENTE") { "PENDIENTE: " } else { "" };
    cfg["fuentes"]["conductores"] = format!("{pendiente}importado de REDCAD ({origen}): {detalle}").into();
    if let Some(p) = r.parametros {
        for (k, v) in [("calificacion_kw_lote", p.calificacion_kw_lote), ("fs_sp", p.fs_sp), ("fp_sp", p.fp_sp), ("fs_ce", 1.0),
            ("kw_lampara", p.kw_lampara), ("fs_ap", 1.0), ("fp_ap", p.fp_ap), ("factor_carga", p.factor_carga)] {
            cfg[k] = v.into();
        }
        for k in ["calificacion_kw_lote", "fs_sp"] {
            cfg["fuentes"][k] = format!("REDCAD {origen} (valor del proyecto; verificar contra la norma DGE)").into();
        }
    }
    if let Some(t) = sed.and_then(|i| r.seds.get(i)).and_then(|s| s.1.as_ref()) {
        let v = t.kv_bt * 1000.0;
        let vfn = if t.fases == 3 { v / 3f64.sqrt() } else { v / 2.0 }; // 3ø: V/√3; 1ø y 2ø (440/220 V): V/2
        for (k, x) in [("tension_V", v), ("tension_fn_V", vfn), ("tension_ap_V", vfn), ("transformador_kva", t.kva)] {
            cfg[k] = x.into();
        }
        cfg["sistema"] = "3F".into();
        cfg["fuentes"]["transformador"] = format!("REDCAD {origen}: {}", t.nombre).into();
    }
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
