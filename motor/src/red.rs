//! GridCraft: red radial (MT/BT) por sumatoria de potencias. Port de `gridcraft/red.py`.

use std::collections::HashMap;

use crate::catalogos::leer_csv;
use crate::linea::fmt_g;

/// Nodo de la red: el tramo `padre → nodo` lleva su longitud y conductor.
#[derive(Clone, Debug, Default)]
pub struct Nodo {
    pub nodo: String,
    pub padre: String,
    pub longitud_m: f64,
    pub conductor: String,
    pub lotes: f64,
    pub kw_ce: f64,
    pub lamparas: f64,
    pub este: Option<f64>,
    pub norte: Option<f64>,
    /// Estructura del nodo para el metrado (opcional).
    pub estructura: EstructuraBt,
}

/// Datos de la estructura de un nodo para el metrado (columnas opcionales del CSV de nodos).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EstructuraBt {
    /// Armado: `E1/S`, `2E3/S` (2 unidades), `E3+E3/S` (uno de cada).
    pub armado: String,
    pub soporte: String,
    pub n_soportes: f64,
    pub pat: String,
    pub caja: String,
    pub pastoral: String,
    pub retenida: String,
    pub n_retenidas: f64,
    /// (tipo, cantidad, servicio particular) — `false` = alumbrado público.
    pub conectores: Vec<(String, f64, bool)>,
    /// Acometidas: `C`/`L`/`X` (corta, larga, extra larga) + `3` si es trifásica + `M` con murete.
    pub acometidas: Vec<String>,
}

/// Renglón del metrado de la red.
#[derive(Clone, Debug, PartialEq)]
pub struct FilaMetradoRed {
    pub item: String,
    pub codigo: String,
    pub unidad: String,
    pub cantidad: f64,
}

/// Armado con multiplicador y suma: `2E3/S` -> [(2, E3/S)], `E3+E3/S` -> [(1, E3), (1, E3/S)].
pub fn partes_armado(a: &str) -> Vec<(f64, String)> {
    a.split('+')
        .map(str::trim)
        .filter(|t| !t.is_empty() && *t != "-")
        .map(|t| {
            let d: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
            if d.is_empty() || d.len() == t.len() { (1.0, t.to_string()) } else { (d.parse().unwrap_or(1.0), t[d.len()..].to_string()) }
        })
        .collect()
}

/// Metrado de la red (como el «Metrado de Redes Secundarias» de REDCAD): armados, soportes,
/// puestas a tierra, retenidas, cajas, pastorales, puntos de iluminación, conectores,
/// acometidas y conductor (km por formación, suma de vanos sin recargo).
pub fn metrado(red: &Red) -> Vec<FilaMetradoRed> {
    use std::collections::BTreeMap;
    let mut grupos: Vec<(&str, &str, BTreeMap<String, f64>)> = ["Armado", "Soporte", "Puesta a tierra", "Retenida", "Caja de derivación",
        "Pastoral", "Punto de iluminación", "Conector", "Acometida", "Conductor"]
        .iter()
        .map(|g| (*g, if *g == "Conductor" { "km" } else { "und" }, BTreeMap::new()))
        .collect();
    let mut sumar = |g: usize, k: &str, v: f64| {
        let k = k.trim();
        if !k.is_empty() && k != "-" && v != 0.0 {
            *grupos[g].2.entry(k.to_string()).or_default() += v;
        }
    };
    for n in &red.nodos {
        let e = &n.estructura;
        for (m, c) in partes_armado(&e.armado) {
            sumar(0, &c, m);
        }
        sumar(1, &e.soporte, if e.n_soportes > 0.0 { e.n_soportes } else { 1.0 });
        sumar(2, &e.pat, 1.0);
        sumar(3, &e.retenida, if e.n_retenidas > 0.0 { e.n_retenidas } else { 1.0 });
        sumar(4, &e.caja, 1.0);
        sumar(5, &e.pastoral, 1.0);
        sumar(6, "Puntos de iluminación", n.lamparas);
        for (t, q, sp) in &e.conectores {
            sumar(7, &format!("{t}-{}", if *sp { "SP" } else { "AP" }), *q);
        }
        for a in &e.acometidas {
            let a = a.to_uppercase();
            let largo = match a.chars().next() {
                Some('L') => "Largas",
                Some('X') => "Extra Largas",
                _ => "Cortas",
            };
            sumar(8, &format!("Acometidas {largo}"), 1.0);
            sumar(8, if a.contains('3') { "Acometidas 3φ" } else { "Acometidas 1φ" }, 1.0);
            if a.contains('M') {
                sumar(8, &format!("Muretes en acometidas {}", largo.to_lowercase()), 1.0);
            }
        }
        if !n.padre.is_empty() && n.longitud_m > 0.0 {
            sumar(9, &n.conductor, n.longitud_m / 1000.0);
        }
    }
    grupos
        .into_iter()
        // redondeo a 1e-6: la suma de vanos en km arrastra error binario (0.115 → 0.11500000000000002)
        .flat_map(|(g, u, m)| m.into_iter().map(move |(k, v)| FilaMetradoRed { item: g.into(), codigo: k, unidad: u.into(), cantidad: (v * 1e6).round() / 1e6 }))
        .collect()
}

/// Materiales por armado de la Norma DGE RD 023-2003 (plantilla `materiales_bt.csv`).
pub const MATERIALES_BT: &str = include_str!("../../data/plantillas/materiales_bt.csv");

/// Materiales del metrado (cantidad por unidad × unidades): armados (`E'n` usa los de `En`),
/// retenidas, puesta a tierra, pastorales y acometidas cuyo código esté en la tabla.
/// Devuelve los materiales y los armados que no están en la tabla.
pub fn materiales(metrado: &[FilaMetradoRed], tabla_csv: &str) -> Result<(Vec<FilaMetradoRed>, Vec<String>), String> {
    use std::collections::BTreeMap;
    let tabla = leer_csv(tabla_csv)?;
    let mut por: BTreeMap<(String, String), f64> = BTreeMap::new();
    let mut faltan = Vec::new();
    for m in metrado.iter().filter(|m| m.item != "Conductor") {
        let base = if m.item == "Armado" { m.codigo.replace('\'', "") } else { m.codigo.clone() };
        let filas: Vec<_> = tabla.iter().filter(|f| f.get("armado").map(|a| a.trim()) == Some(base.as_str())).collect();
        if filas.is_empty() && m.item == "Armado" {
            faltan.push(m.codigo.clone());
        }
        for f in filas {
            let q: f64 = f.get("cantidad").and_then(|x| x.trim().replace(',', ".").parse().ok()).unwrap_or(0.0);
            let k = (f.get("material").cloned().unwrap_or_default(), f.get("unidad").cloned().unwrap_or_default());
            *por.entry(k).or_default() += q * m.cantidad;
        }
    }
    let filas = por
        .into_iter()
        .map(|((mat, u), q)| FilaMetradoRed { item: "Material".into(), codigo: mat, unidad: u, cantidad: crate::numerico::redondear(q, 3) })
        .collect();
    Ok((filas, faltan))
}

/// Metrado de GridCraft -> `rubro, uc, cantidad` para PresuCraft.
pub fn metrado_presupuesto(filas: &[FilaMetradoRed], rubro: &str) -> String {
    let mut out = String::from("rubro,uc,cantidad
");
    for f in filas {
        let uc = if f.codigo.contains(',') || f.codigo.contains('"') { format!("\"{}\"", f.codigo.replace('"', "\"\"")) } else { f.codigo.clone() };
        out.push_str(&format!("{rubro},{uc},{}
", f.cantidad));
    }
    out
}

/// Conductor de la red (Ω/km, A).
#[derive(Clone, Debug, Default)]
pub struct ConductorRed {
    pub formacion: String,
    pub k_ohm_km: Option<f64>,
    pub r_ohm_km: Option<f64>,
    pub x_ohm_km: Option<f64>,
    pub k_ap_ohm_km: Option<f64>,
    pub r_ap_ohm_km: Option<f64>,
    pub corriente_max_a: Option<f64>,
    pub fuente: String,
    /// Fases del tramo (1, 2 o 3). Si se indica, cada tramo se calcula con sus fases (como REDCAD).
    pub fases: Option<f64>,
}

/// Datos de una red radial.
#[derive(Clone, Debug)]
pub struct Red {
    pub nombre: String,
    /// "3F" o "1F".
    pub sistema: String,
    pub tension_v: f64,
    pub nodos: Vec<Nodo>,
    pub conductores: Vec<ConductorRed>,
    pub calificacion_kw_lote: f64,
    pub fs_sp: f64,
    pub fp_sp: f64,
    pub fs_ce: f64,
    pub kw_lampara: f64,
    pub fs_ap: f64,
    pub fp_ap: f64,
    pub tension_ap_v: Option<f64>,
    /// Tensión fase-neutro para tramos de 1 fase (por defecto V/√3; 220 V en 440/220 V).
    pub tension_fn_v: Option<f64>,
    pub caida_max_pct: f64,
    pub perdidas_max_pct: f64,
    pub factor_carga: f64,
    pub transformador_kva: f64,
    pub factor_sobrecarga: f64,
    /// `[(abonados, fs)]` escalonada.
    pub tabla_fs: Vec<(f64, f64)>,
    pub fuentes: HashMap<String, String>,
}

pub const PARAMETROS_NORMATIVOS: [&str; 4] = ["calificacion_kw_lote", "fs_sp", "caida_max_pct", "conductores"];

impl Red {
    pub fn fs_efectivo(&self) -> f64 {
        let n = self.nodos.iter().map(|x| x.lotes).sum::<f64>().trunc();
        let mut tabla = self.tabla_fs.clone();
        tabla.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mut fs = self.fs_sp;
        for (umbral, v) in tabla {
            if n >= umbral {
                fs = v;
            }
        }
        fs
    }

    pub fn avisos_fuentes(&self) -> Vec<String> {
        PARAMETROS_NORMATIVOS
            .iter()
            .filter_map(|k| {
                let f = self.fuentes.get(*k).map(|s| s.trim().to_string()).unwrap_or_default();
                let u = f.to_uppercase();
                if f.is_empty() || u.contains("PENDIENTE") || u.contains("EJEMPLO") {
                    Some(format!("PENDIENTE_REVISION: '{k}' -> {}", if f.is_empty() { "sin fuente" } else { &f }))
                } else {
                    None
                }
            })
            .collect()
    }
}

/// Fila por tramo (valores redondeados como en la planilla de Python).
#[derive(Clone, Debug, Default)]
pub struct FilaRed {
    pub nodo: String,
    pub padre: String,
    pub longitud_m: f64,
    pub formacion: String,
    pub lotes: f64,
    pub p_sp_kw: f64,
    pub p_acum_kw: f64,
    pub k_ohm_km: f64,
    pub i_a: f64,
    pub dv_tramo_v: f64,
    pub dv_acum_v: f64,
    pub dv_pct: f64,
    pub perdidas_w: f64,
    pub i_max_a: Option<f64>,
    /// (P acum. AP kW, I AP A, %ΔV AP, pérdidas AP W) si el conductor tiene hilo de AP.
    pub ap: Option<(f64, f64, f64, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AlertaRed {
    pub elemento: String,
    pub codigo: String,
    pub exceso: f64,
    pub detalle: String,
}

#[derive(Clone, Debug)]
pub struct ResultadoRed {
    pub tramos: Vec<FilaRed>,
    /// Parámetro → valor (en el orden de la planilla).
    pub resumen: Vec<(String, f64)>,
    pub avisos: Vec<String>,
    pub alertas: Vec<AlertaRed>,
}

impl ResultadoRed {
    pub fn cumple(&self) -> bool {
        self.alertas.is_empty()
    }

    pub fn resumen(&self, k: &str) -> Option<f64> {
        self.resumen.iter().find(|x| x.0 == k).map(|x| x.1)
    }
}

fn rd(x: f64, d: i32) -> f64 {
    crate::numerico::redondear(x, d as usize)
}

/// (k de corriente, conductores con pérdidas, c de K desde r y x).
fn sistema(s: &str) -> Option<(f64, f64, f64)> {
    match s {
        "3F" => Some((3f64.sqrt(), 3.0, 3f64.sqrt())),
        "1F" => Some((1.0, 2.0, 2.0)),
        _ => None,
    }
}

fn factor_k(c: &ConductorRed, sist: &str, fp: f64, ap: bool) -> Option<f64> {
    let (k, r, x) = if ap { (c.k_ap_ohm_km, c.r_ap_ohm_km, Some(0.0)) } else { (c.k_ohm_km, c.r_ohm_km, c.x_ohm_km) };
    if let Some(k) = k {
        return Some(k);
    }
    let r = r?;
    let cc = if ap { 2.0 } else { sistema(sist).unwrap().2 };
    Some(cc * (r * fp + x.unwrap_or(0.0) * (1.0 - fp * fp).sqrt()))
}

/// Índices de la raíz a las hojas (DFS como en Python); valida árbol con una sola raíz.
fn orden_topologico(n: &[Nodo]) -> Result<Vec<usize>, String> {
    let raices: Vec<usize> = (0..n.len()).filter(|&i| n[i].padre.is_empty()).collect();
    if raices.len() != 1 {
        return Err(format!("La red debe tener una sola raíz (padre vacío); hay {}", raices.len()));
    }
    let mut vistos = std::collections::BTreeSet::new();
    let mut rep = std::collections::BTreeSet::new();
    for x in n {
        if !vistos.insert(x.nodo.clone()) {
            rep.insert(x.nodo.clone());
        }
    }
    if !rep.is_empty() {
        return Err(format!("Nodos repetidos: {rep:?}"));
    }
    let mut hijos: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, x) in n.iter().enumerate() {
        if !x.padre.is_empty() {
            hijos.entry(&x.padre).or_default().push(i);
        }
    }
    let faltan: std::collections::BTreeSet<&str> = hijos.keys().copied().filter(|p| !vistos.contains(*p)).collect();
    if !faltan.is_empty() {
        return Err(format!("Padres inexistentes: {faltan:?}"));
    }
    let (mut orden, mut pila) = (Vec::new(), vec![raices[0]]);
    while let Some(i) = pila.pop() {
        orden.push(i);
        if let Some(h) = hijos.get(n[i].nodo.as_str()) {
            pila.extend(h.iter().rev());
        }
    }
    if orden.len() != n.len() {
        return Err("La red tiene ciclos o nodos desconectados de la raíz".into());
    }
    Ok(orden)
}

/// Flujo radial por sumatoria de potencias.
pub fn calcular(red: &Red) -> Result<ResultadoRed, String> {
    let (k_i, n_f, _) = sistema(&red.sistema).ok_or_else(|| format!("Sistema {:?}; use [\"1F\", \"3F\"]", red.sistema))?;
    let n = &red.nodos;
    let orden = orden_topologico(n)?;
    let mut avisos = red.avisos_fuentes();
    let cat: HashMap<&str, &ConductorRed> = red.conductores.iter().map(|c| (c.formacion.as_str(), c)).collect();
    let mut sin_cat: Vec<&str> =
        n.iter().filter(|x| !x.padre.is_empty() && !cat.contains_key(x.conductor.as_str())).map(|x| x.conductor.as_str()).collect();
    sin_cat.sort();
    sin_cat.dedup();
    if !sin_cat.is_empty() {
        return Err(format!("Conductores no definidos en el catálogo: {sin_cat:?}"));
    }
    let pend: Vec<&str> = red
        .conductores
        .iter()
        .filter(|c| c.fuente.is_empty() || c.fuente.to_uppercase().contains("PENDIENTE"))
        .map(|c| c.formacion.as_str())
        .collect();
    if !pend.is_empty() {
        avisos.push(format!("PENDIENTE_REVISION: catálogo de conductores sin fuente ({})", pend.join(", ")));
    }

    let fs = red.fs_efectivo();
    let p_sp: Vec<f64> = n.iter().map(|x| x.lotes * red.calificacion_kw_lote * fs + x.kw_ce * red.fs_ce).collect();
    let p_ap: Vec<f64> = n.iter().map(|x| x.lamparas * red.kw_lampara * red.fs_ap).collect();
    let v_ap = red.tension_ap_v.filter(|&v| v != 0.0).unwrap_or(if red.sistema == "3F" {
        red.tension_v / 3f64.sqrt()
    } else {
        red.tension_v
    });
    // fases por tramo (REDCAD): todos los conductores usados deben declararlas
    let por_tramo = red.conductores.iter().any(|c| c.fases.is_some());
    if por_tramo {
        let mut sin: Vec<&str> = n
            .iter()
            .filter(|x| !x.padre.is_empty() && cat[x.conductor.as_str()].fases.is_none())
            .map(|x| x.conductor.as_str())
            .collect();
        sin.sort();
        sin.dedup();
        if !sin.is_empty() {
            return Err(format!("Conductores sin 'fases' (si una formación las declara, todas deben): {sin:?}"));
        }
    }
    let v_fn = red.tension_fn_v.filter(|&v| v > 0.0).unwrap_or(red.tension_v / 3f64.sqrt());
    let v_ap = if por_tramo { red.tension_ap_v.filter(|&v| v != 0.0).unwrap_or(v_fn) } else { v_ap };
    let ap_sep = |f: &str| cat.get(f).is_some_and(|c| c.k_ap_ohm_km.is_some() || c.r_ap_ohm_km.is_some());

    let pos: HashMap<&str, usize> = n.iter().enumerate().map(|(i, x)| (x.nodo.as_str(), i)).collect();
    let (mut acum_sp, mut acum_ap) = (p_sp.clone(), p_ap.clone());
    for &i in orden.iter().rev() {
        if !n[i].padre.is_empty() {
            let j = pos[n[i].padre.as_str()];
            acum_sp[j] += acum_sp[i];
            acum_ap[j] += acum_ap[i];
        }
    }

    let (mut dv_sp, mut dv_ap): (HashMap<&str, f64>, HashMap<&str, f64>) = (HashMap::new(), HashMap::new());
    let mut tramos = Vec::new();
    for &i in &orden {
        let (nodo, padre) = (n[i].nodo.as_str(), n[i].padre.as_str());
        if padre.is_empty() {
            dv_sp.insert(nodo, 0.0);
            dv_ap.insert(nodo, 0.0);
            continue;
        }
        let c = cat[n[i].conductor.as_str()];
        let l = n[i].longitud_m / 1000.0;
        let sep = ap_sep(&n[i].conductor);
        let p = acum_sp[i] + if sep { 0.0 } else { acum_ap[i] };
        let k = factor_k(c, &red.sistema, red.fp_sp, false)
            .ok_or_else(|| format!("Conductor {}: falta k_ohm_km o r_ohm_km", c.formacion))?;
        // ponytail: en modo por tramo la caída se acumula en V fase-neutro (%ΔV sobre V fase-neutro)
        // corriente con la tensión real en el extremo emisor del tramo (como REDCAD)
        let caida = if por_tramo { (v_fn - dv_sp[padre]) / v_fn } else { 1.0 };
        let (corr, dv, nf) = match c.fases.filter(|_| por_tramo).map(|f| f.round() as i64) {
            Some(1) => {
                let i = p * 1e3 / (v_fn * caida * red.fp_sp);
                (i, k * i * l, 1.0)
            }
            Some(f) => {
                let ki = if f == 3 { 3f64.sqrt() } else { 1.0 };
                let i = p * 1e3 / (ki * red.tension_v * caida * red.fp_sp);
                (i, k * i * l * v_fn / red.tension_v, f as f64)
            }
            None => {
                let i = p * 1e3 / (k_i * red.tension_v * red.fp_sp);
                (i, k * i * l, n_f)
            }
        };
        let perd = c.r_ohm_km.map_or(f64::NAN, |r| nf * corr * corr * r * l);
        let acum = dv_sp[padre] + dv;
        dv_sp.insert(nodo, acum);
        let ap = if sep {
            let v_ap_emisor = if por_tramo { v_ap - dv_ap[padre] } else { v_ap };
            let i_ap = acum_ap[i] * 1e3 / (v_ap_emisor * red.fp_ap);
            let k_ap = factor_k(c, &red.sistema, red.fp_ap, true).unwrap_or(f64::NAN);
            let a = dv_ap[padre] + k_ap * i_ap * l;
            dv_ap.insert(nodo, a);
            let n_ap = if por_tramo { 1.0 } else { 2.0 };
            let perd_ap = c.r_ap_ohm_km.map_or(f64::NAN, |r| rd(n_ap * i_ap * i_ap * r * l, 2));
            Some((rd(acum_ap[i], 3), rd(i_ap, 2), rd(100.0 * a / v_ap, 3), perd_ap))
        } else {
            let a = dv_ap[padre];
            dv_ap.insert(nodo, a);
            None
        };
        tramos.push(FilaRed {
            nodo: nodo.into(),
            padre: padre.into(),
            longitud_m: rd(l * 1e3, 2),
            formacion: c.formacion.clone(),
            lotes: n[i].lotes,
            p_sp_kw: rd(p_sp[i], 3),
            p_acum_kw: rd(p, 3),
            k_ohm_km: rd(k, 4),
            i_a: rd(corr, 2),
            dv_tramo_v: rd(dv, 3),
            dv_acum_v: rd(acum, 3),
            dv_pct: rd(100.0 * acum / if por_tramo { v_fn } else { red.tension_v }, 3),
            perdidas_w: rd(perd, 2),
            i_max_a: c.corriente_max_a,
            ap,
        });
    }

    let raiz = orden[0];
    let md = acum_sp[raiz] + acum_ap[raiz];
    let nansum = |it: &mut dyn Iterator<Item = f64>| it.filter(|x| !x.is_nan()).sum::<f64>();
    let perd_kw = (nansum(&mut tramos.iter().map(|t| t.perdidas_w))
        + nansum(&mut tramos.iter().filter_map(|t| t.ap.map(|a| a.3))))
        / 1e3;
    let hay_ap = tramos.iter().any(|t| t.ap.is_some());
    let mut resumen: Vec<(String, f64)> = vec![
        ("Abonados".into(), n.iter().map(|x| x.lotes).sum::<f64>().trunc()),
        ("Factor de simultaneidad SP".into(), fs),
        ("M.D. SP (kW)".into(), rd(acum_sp[raiz], 3)),
        ("M.D. AP (kW)".into(), rd(acum_ap[raiz], 3)),
        ("M.D. total (kW)".into(), rd(md, 3)),
        ("Potencia aparente (kVA)".into(), rd(acum_sp[raiz] / red.fp_sp + acum_ap[raiz] / red.fp_ap, 3)),
        ("Pérdidas (kW)".into(), rd(perd_kw, 4)),
        ("Pérdidas (% M.D.)".into(), if md != 0.0 { rd(100.0 * perd_kw / md, 3) } else { 0.0 }),
        ("%ΔV máx.".into(), tramos.iter().map(|t| t.dv_pct).fold(0.0f64, f64::max)),
    ];
    if hay_ap {
        let m = tramos.iter().filter_map(|t| t.ap.map(|a| a.2)).fold(f64::NEG_INFINITY, f64::max);
        resumen.push(("%ΔV AP máx.".into(), m));
    }
    if red.factor_carga != 0.0 {
        let fper = 0.3 * red.factor_carga + 0.7 * red.factor_carga * red.factor_carga;
        resumen.push(("Factor de pérdidas".into(), rd(fper, 4)));
        resumen.push(("Energía perdida (kWh/año)".into(), rd(perd_kw * fper * 8760.0, 1)));
        resumen.push(("Energía vendida (kWh/año)".into(), rd(md * red.factor_carga * 8760.0, 1)));
    }

    let mut al: Vec<AlertaRed> = Vec::new();
    let mut add = |elem: String, cod: &str, ev: f64, perm: f64, det: String| {
        if perm > 0.0 && ev > perm + 1e-9 {
            al.push(AlertaRed { elemento: elem, codigo: cod.into(), exceso: rd(100.0 * (ev - perm) / perm, 1), detalle: det });
        }
    };
    for t in &tramos {
        if red.caida_max_pct != 0.0 {
            add(t.nodo.clone(), "DV", t.dv_pct, red.caida_max_pct, format!("%ΔV {:.2} % > {} %", t.dv_pct, fmt_g(red.caida_max_pct)));
        }
        if let Some(im) = t.i_max_a {
            add(format!("{}-{}", t.padre, t.nodo), "I", t.i_a, im, format!("I {:.1} A > {} A", t.i_a, fmt_g(im)));
        }
    }
    if red.caida_max_pct != 0.0 {
        for t in &tramos {
            if let Some(a) = t.ap.filter(|a| !a.2.is_nan()) {
                add(t.nodo.clone(), "DV-AP", a.2, red.caida_max_pct, format!("%ΔV AP {:.2} % > {} %", a.2, fmt_g(red.caida_max_pct)));
            }
        }
    }
    let r = |k: &str| resumen.iter().find(|x| x.0 == k).unwrap().1;
    if red.perdidas_max_pct != 0.0 {
        let v = r("Pérdidas (% M.D.)");
        add(red.nombre.clone(), "PERD", v, red.perdidas_max_pct, format!("pérdidas {v:.2} % > {} %", fmt_g(red.perdidas_max_pct)));
    }
    if red.transformador_kva != 0.0 {
        let cap = red.transformador_kva * red.factor_sobrecarga;
        let v = r("Potencia aparente (kVA)");
        add(n[raiz].nodo.clone(), "TR", v, cap, format!("{v:.1} kVA > {cap:.1} kVA"));
    }
    al.sort_by(|a, b| b.exceso.partial_cmp(&a.exceso).unwrap());
    Ok(ResultadoRed { tramos, resumen, avisos, alertas: al })
}

/// Nodos y conductores desde el texto de sus CSV.
pub fn leer_tablas(nodos_csv: &str, conductores_csv: &str) -> Result<(Vec<Nodo>, Vec<ConductorRed>), String> {
    let num = |f: &std::collections::BTreeMap<String, String>, k: &str| {
        f.get(k).and_then(|s| s.replace(',', ".").parse::<f64>().ok()).filter(|v| v.is_finite())
    };
    let txt = |f: &std::collections::BTreeMap<String, String>, k: &str| f.get(k).cloned().unwrap_or_default();
    let nodos = leer_csv(nodos_csv)?
        .iter()
        .map(|f| Nodo {
            nodo: txt(f, "nodo"),
            padre: txt(f, "padre"),
            longitud_m: num(f, "longitud_m").unwrap_or(0.0),
            conductor: txt(f, "conductor"),
            lotes: num(f, "lotes").unwrap_or(0.0),
            kw_ce: num(f, "kw_ce").unwrap_or(0.0),
            lamparas: num(f, "lamparas").unwrap_or(0.0),
            este: num(f, "este"),
            norte: num(f, "norte"),
            estructura: EstructuraBt {
                armado: txt(f, "armado"),
                soporte: txt(f, "soporte"),
                n_soportes: num(f, "n_soportes").unwrap_or(0.0),
                pat: txt(f, "pat"),
                caja: txt(f, "caja"),
                pastoral: txt(f, "pastoral"),
                retenida: txt(f, "retenida"),
                n_retenidas: num(f, "n_retenidas").unwrap_or(0.0),
                // "CFF35-16:3:SP; CNN25-25:1:AP"
                conectores: txt(f, "conectores")
                    .split(';')
                    .filter_map(|c| {
                        let p: Vec<&str> = c.split(':').map(str::trim).collect();
                        (!p[0].is_empty()).then(|| {
                            (p[0].to_string(), p.get(1).and_then(|q| q.parse().ok()).unwrap_or(1.0), p.get(2).map_or(true, |s| !s.eq_ignore_ascii_case("AP")))
                        })
                    })
                    .collect(),
                acometidas: txt(f, "acometidas").split(';').map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect(),
            },
        })
        .collect();
    let cond = leer_csv(conductores_csv)?
        .iter()
        .map(|f| ConductorRed {
            formacion: txt(f, "formacion"),
            k_ohm_km: num(f, "k_ohm_km"),
            r_ohm_km: num(f, "r_ohm_km"),
            x_ohm_km: num(f, "x_ohm_km"),
            k_ap_ohm_km: num(f, "k_ap_ohm_km"),
            r_ap_ohm_km: num(f, "r_ap_ohm_km"),
            corriente_max_a: num(f, "corriente_max_A"),
            fuente: txt(f, "fuente"),
            fases: num(f, "fases"),
        })
        .collect();
    Ok((nodos, cond))
}

fn leer_relativo(base: &std::path::Path, cfg: &serde_json::Value, k: &str) -> Result<String, String> {
    let r = cfg.get(k).and_then(|v| v.as_str()).ok_or(format!("proyecto: falta '{k}'"))?;
    let ruta = base.join(r);
    std::fs::read(&ruta).map(|b| String::from_utf8_lossy(&b).into_owned()).map_err(|e| format!("{}: {e}", ruta.display()))
}

/// Texto → mapa de fuentes (`"fuentes": {...}` del JSON).
pub(crate) fn fuentes_json(cfg: &serde_json::Value) -> HashMap<String, String> {
    cfg.get("fuentes")
        .and_then(|v| v.as_object())
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().map(String::from).unwrap_or_else(|| v.to_string()))).collect())
        .unwrap_or_default()
}

/// Lee una red `.json` (parámetros + `nodos` y `conductores` CSV con rutas relativas).
/// Lotes (viviendas) con coordenadas, de `lotes.csv` junto al `red.json` (columnas `lote,nodo,este,norte`):
/// solo para dibujar la acometida de cada lote a su poste. Sin archivo, lista vacía.
pub fn leer_lotes(red_json: &std::path::Path) -> Result<Vec<(String, String, [f64; 2])>, String> {
    let r = red_json.with_file_name("lotes.csv");
    let Ok(t) = std::fs::read_to_string(&r) else { return Ok(Vec::new()) };
    let n = |f: &std::collections::BTreeMap<String, String>, k: &str| f.get(k).and_then(|s| s.replace(',', ".").parse::<f64>().ok());
    leer_csv(&t)?
        .iter()
        .enumerate()
        .map(|(i, f)| match (f.get("nodo"), n(f, "este"), n(f, "norte")) {
            (Some(nodo), Some(e), Some(no)) => Ok((f.get("lote").filter(|x| !x.is_empty()).cloned().unwrap_or_else(|| format!("L{}", i + 1)), nodo.clone(), [e, no])),
            _ => Err(format!("{}: fila {} sin nodo, este o norte", r.display(), i + 2)),
        })
        .collect()
}

pub fn cargar(ruta: &std::path::Path) -> Result<Red, String> {
    let bytes = std::fs::read(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    if crate::esolutions::es_redcad(&bytes) {
        return Err(format!("{}: es un proyecto de REDCAD; ábralo con «Abrir red…» para importarlo", ruta.display()));
    }
    let texto = String::from_utf8(bytes).map_err(|e| format!("{}: {e}", ruta.display()))?;
    let cfg: serde_json::Value = serde_json::from_str(&texto).map_err(|e| format!("{}: {e}", ruta.display()))?;
    let base = ruta.parent().unwrap_or(std::path::Path::new("."));
    let (nodos, conductores) = leer_tablas(&leer_relativo(base, &cfg, "nodos")?, &leer_relativo(base, &cfg, "conductores")?)?;
    let f = |k: &str, d: Option<f64>| cfg.get(k).and_then(|v| v.as_f64()).or(d).ok_or(format!("proyecto: falta '{k}'"));
    Ok(Red {
        nombre: cfg.get("nombre").and_then(|v| v.as_str()).map(String::from)
            .unwrap_or_else(|| ruta.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()),
        sistema: cfg.get("sistema").and_then(|v| v.as_str()).ok_or("proyecto: falta 'sistema'")?.into(),
        tension_v: f("tension_V", None)?,
        nodos,
        conductores,
        calificacion_kw_lote: f("calificacion_kw_lote", None)?,
        fs_sp: f("fs_sp", None)?,
        fp_sp: f("fp_sp", Some(0.9))?,
        fs_ce: f("fs_ce", Some(1.0))?,
        kw_lampara: f("kw_lampara", Some(0.0))?,
        fs_ap: f("fs_ap", Some(1.0))?,
        fp_ap: f("fp_ap", Some(1.0))?,
        tension_ap_v: cfg.get("tension_ap_V").and_then(|v| v.as_f64()),
        tension_fn_v: cfg.get("tension_fn_V").and_then(|v| v.as_f64()),
        caida_max_pct: f("caida_max_pct", Some(0.0))?,
        perdidas_max_pct: f("perdidas_max_pct", Some(0.0))?,
        factor_carga: f("factor_carga", Some(0.0))?,
        transformador_kva: f("transformador_kva", Some(0.0))?,
        factor_sobrecarga: f("factor_sobrecarga", Some(1.0))?,
        tabla_fs: cfg.get("tabla_fs").and_then(|v| v.as_array()).map(|a| {
            a.iter().filter_map(|p| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?))).collect()
        }).unwrap_or_default(),
        fuentes: fuentes_json(&cfg),
    })
}

/// Guarda la red: actualiza el JSON (parámetros; conserva las claves que no conoce) y reescribe
/// el CSV de nodos (con las columnas de estructura) y el de conductores. Los comentarios `#` de
/// los CSV no se conservan.
pub fn guardar(red: &Red, ruta: &std::path::Path) -> Result<(), String> {
    use serde_json::{json, Map, Value};
    let mut cfg: Map<String, Value> = std::fs::read_to_string(ruta)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let nombre = |k: &str, d: &str| cfg.get(k).and_then(|v| v.as_str()).unwrap_or(d).to_string();
    let (f_nodos, f_cond) = (nombre("nodos", "nodos.csv"), nombre("conductores", "conductores_bt.csv"));
    let opt = |v: Option<f64>| v.map_or(Value::Null, |x| json!(x));
    for (k, v) in [
        ("nombre", json!(red.nombre)),
        ("nodos", json!(f_nodos)),
        ("conductores", json!(f_cond)),
        ("sistema", json!(red.sistema)),
        ("tension_V", json!(red.tension_v)),
        ("calificacion_kw_lote", json!(red.calificacion_kw_lote)),
        ("fs_sp", json!(red.fs_sp)),
        ("tabla_fs", json!(red.tabla_fs.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>())),
        ("fp_sp", json!(red.fp_sp)),
        ("fs_ce", json!(red.fs_ce)),
        ("kw_lampara", json!(red.kw_lampara)),
        ("fs_ap", json!(red.fs_ap)),
        ("fp_ap", json!(red.fp_ap)),
        ("tension_ap_V", opt(red.tension_ap_v)),
        ("tension_fn_V", opt(red.tension_fn_v)),
        ("caida_max_pct", json!(red.caida_max_pct)),
        ("perdidas_max_pct", json!(red.perdidas_max_pct)),
        ("factor_carga", json!(red.factor_carga)),
        ("transformador_kva", json!(red.transformador_kva)),
        ("factor_sobrecarga", json!(red.factor_sobrecarga)),
        ("fuentes", Value::Object(red.fuentes.iter().map(|(k, v)| (k.clone(), json!(v))).collect())),
    ] {
        if v.is_null() {
            cfg.remove(k);
        } else {
            cfg.insert(k.into(), v);
        }
    }
    let base = ruta.parent().unwrap_or(std::path::Path::new("."));
    let num = |x: f64| if x.is_nan() { String::new() } else { x.to_string() };
    let on = |x: Option<f64>| x.map(num).unwrap_or_default();
    let mut w = csv::Writer::from_writer(Vec::new());
    let err = |e: csv::Error| e.to_string();
    w.write_record([
        "nodo", "padre", "longitud_m", "conductor", "lotes", "kw_ce", "lamparas", "este", "norte", "armado", "soporte", "n_soportes",
        "pat", "caja", "pastoral", "retenida", "n_retenidas", "conectores", "acometidas",
    ])
    .map_err(err)?;
    for n in &red.nodos {
        let e = &n.estructura;
        let conectores = e
            .conectores
            .iter()
            .map(|(t, q, sp)| format!("{t}:{}:{}", num(*q), if *sp { "SP" } else { "AP" }))
            .collect::<Vec<_>>()
            .join(";");
        let nz = |x: f64| if x == 0.0 { String::new() } else { num(x) };
        w.write_record([
            n.nodo.clone(), n.padre.clone(), if n.padre.is_empty() { String::new() } else { num(n.longitud_m) }, n.conductor.clone(),
            num(n.lotes), num(n.kw_ce), num(n.lamparas), on(n.este), on(n.norte), e.armado.clone(), e.soporte.clone(),
            nz(e.n_soportes), e.pat.clone(), e.caja.clone(), e.pastoral.clone(), e.retenida.clone(), nz(e.n_retenidas), conectores,
            e.acometidas.join(";"),
        ])
        .map_err(err)?;
    }
    let nodos = w.into_inner().map_err(|e| e.to_string())?;
    let mut w = csv::Writer::from_writer(Vec::new());
    w.write_record(["formacion", "k_ohm_km", "r_ohm_km", "x_ohm_km", "k_ap_ohm_km", "r_ap_ohm_km", "corriente_max_A", "fases", "fuente"])
        .map_err(err)?;
    for c in &red.conductores {
        w.write_record([
            c.formacion.clone(), on(c.k_ohm_km), on(c.r_ohm_km), on(c.x_ohm_km), on(c.k_ap_ohm_km), on(c.r_ap_ohm_km),
            on(c.corriente_max_a), on(c.fases), c.fuente.clone(),
        ])
        .map_err(err)?;
    }
    let cond = w.into_inner().map_err(|e| e.to_string())?;
    let escribir = |n: &str, b: &[u8]| std::fs::write(base.join(n), b).map_err(|e| format!("{n}: {e}"));
    escribir(&f_nodos, &nodos)?;
    escribir(&f_cond, &cond)?;
    let texto = serde_json::to_string_pretty(&Value::Object(cfg)).map_err(|e| e.to_string())?;
    std::fs::write(ruta, texto + "\n").map_err(|e| format!("{}: {e}", ruta.display()))
}

/// Longitud del tramo padre -> nodo según las coordenadas (m), si ambos las tienen.
pub fn longitud_plano(red: &Red, i: usize) -> Option<f64> {
    let n = &red.nodos[i];
    let p = red.nodos.iter().find(|x| x.nodo == n.padre)?;
    Some((n.este? - p.este?).hypot(n.norte? - p.norte?))
}

/// Grupo de datos de la estructura que se copia a varios postes a la vez.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CampoEstructura {
    Armado,
    /// Soporte y número de soportes.
    Soporte,
    Pat,
    Caja,
    Pastoral,
    /// Retenida y número de retenidas.
    Retenida,
    Conectores,
    Acometidas,
}

impl CampoEstructura {
    pub const TODOS: [CampoEstructura; 8] = [
        Self::Armado, Self::Soporte, Self::Pat, Self::Caja, Self::Pastoral, Self::Retenida, Self::Conectores, Self::Acometidas,
    ];

    pub fn nombre(self) -> &'static str {
        match self {
            Self::Armado => "Armado",
            Self::Soporte => "Soporte",
            Self::Pat => "Puesta a tierra",
            Self::Caja => "Caja derivación",
            Self::Pastoral => "Pastoral",
            Self::Retenida => "Retenida",
            Self::Conectores => "Conectores",
            Self::Acometidas => "Acometidas",
        }
    }
}

/// Copia los `campos` de `modelo` a la estructura de los nodos `indices` (los demás campos no
/// cambian). Devuelve cuántos nodos cambiaron; los índices fuera de rango se ignoran.
pub fn asignar_estructura(red: &mut Red, indices: &[usize], modelo: &EstructuraBt, campos: &[CampoEstructura]) -> usize {
    let mut cambiados = 0;
    for &i in indices {
        let Some(n) = red.nodos.get_mut(i) else { continue };
        let antes = n.estructura.clone();
        let e = &mut n.estructura;
        for c in campos {
            match c {
                CampoEstructura::Armado => e.armado = modelo.armado.clone(),
                CampoEstructura::Soporte => {
                    e.soporte = modelo.soporte.clone();
                    e.n_soportes = modelo.n_soportes;
                }
                CampoEstructura::Pat => e.pat = modelo.pat.clone(),
                CampoEstructura::Caja => e.caja = modelo.caja.clone(),
                CampoEstructura::Pastoral => e.pastoral = modelo.pastoral.clone(),
                CampoEstructura::Retenida => {
                    e.retenida = modelo.retenida.clone();
                    e.n_retenidas = modelo.n_retenidas;
                }
                CampoEstructura::Conectores => e.conectores = modelo.conectores.clone(),
                CampoEstructura::Acometidas => e.acometidas = modelo.acometidas.clone(),
            }
        }
        if n.estructura != antes {
            cambiados += 1;
        }
    }
    cambiados
}

/// Simbología de la red en planta (coordenadas en m), común al plano de la app y al DXF.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SimbolosRed {
    /// Posición de la subestación (nodo raíz).
    pub sed: Option<[f64; 2]>,
    /// Retenidas: del poste al anclaje.
    pub retenidas: Vec<[[f64; 2]; 2]>,
    /// Pastorales: del poste a la luminaria.
    pub pastorales: Vec<[[f64; 2]; 2]>,
    /// Luminarias (extremo del pastoral) con su número de lámparas.
    pub luminarias: Vec<([f64; 2], f64)>,
    /// Tipo de poste (soporte del metrado) junto al poste, p. ej. `8/200`.
    pub tipos: Vec<([f64; 2], String)>,
    /// Postes (todos menos la SED) y si son de madera (soporte con «MAD»).
    pub postes: Vec<([f64; 2], bool)>,
    /// Postes de la SED (1 monoposte, 2 biposte).
    pub sed_postes: usize,
    /// Por retenida: `true` si es vertical (código con «RV»), si no inclinada.
    pub ret_vertical: Vec<bool>,
    /// Puestas a tierra: del poste al extremo del símbolo.
    pub pat: Vec<[[f64; 2]; 2]>,
    /// Fin de circuito: poste terminal y dirección unitaria del último vano.
    pub fines: Vec<([f64; 2], [f64; 2])>,
}

fn unitario(v: [f64; 2]) -> Option<[f64; 2]> {
    let l = v[0].hypot(v[1]);
    (l > 1e-9).then(|| [v[0] / l, v[1] / l])
}

fn rotar(v: [f64; 2], ang: f64) -> [f64; 2] {
    let (s, c) = ang.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

/// Calcula la simbología con un tamaño de símbolo `u` (m): retenida de 3u en contra de la
/// resultante de los vanos (fuera del ángulo, o en prolongación del vano en un terminal; en
/// alineamiento, perpendicular), una por `n_retenidas` separadas 25°; pastoral de 1,5u hacia el
/// lado contrario de la retenida cuando hay pastoral o lámparas. Solo es dibujo: no cambia el
/// cálculo ni el metrado. Los nodos sin coordenadas se omiten.
pub fn simbolos_red(red: &Red, u: f64) -> SimbolosRed {
    let pos = |n: &Nodo| Some([n.este?, n.norte?]);
    let mut s = SimbolosRed::default();
    for n in &red.nodos {
        let Some(p) = pos(n) else { continue };
        let e = &n.estructura;
        if n.padre.is_empty() {
            s.sed = Some(p);
            s.sed_postes = (e.n_soportes.round() as usize).clamp(1, 2);
        } else {
            s.postes.push((p, e.soporte.to_uppercase().contains("MAD")));
            if !red.nodos.iter().any(|x| x.padre == n.nodo) {
                if let Some(d) = red.nodos.iter().find(|x| x.nodo == n.padre).and_then(pos).and_then(|q| unitario([p[0] - q[0], p[1] - q[1]])) {
                    s.fines.push((p, d));
                }
            }
        }
        // vecinos: el padre y los hijos
        let vecinos: Vec<[f64; 2]> = red
            .nodos
            .iter()
            .filter(|x| (!n.padre.is_empty() && x.nodo == n.padre) || x.padre == n.nodo)
            .filter_map(pos)
            .filter_map(|q| unitario([q[0] - p[0], q[1] - p[1]]))
            .collect();
        let suma = vecinos.iter().fold([0.0, 0.0], |a, v| [a[0] + v[0], a[1] + v[1]]);
        let afuera = if vecinos.len() >= 2 && suma[0].hypot(suma[1]) < 0.15 {
            // alineamiento: perpendicular al vano
            [-vecinos[0][1], vecinos[0][0]]
        } else {
            unitario([-suma[0], -suma[1]]).unwrap_or([0.0, -1.0])
        };
        let nr = if e.retenida.is_empty() { 0 } else { e.n_retenidas.round().max(1.0) as usize };
        for k in 0..nr {
            let ang = (k as f64 - (nr as f64 - 1.0) / 2.0) * 25f64.to_radians();
            let d = rotar(afuera, ang);
            s.retenidas.push([p, [p[0] + 3.0 * u * d[0], p[1] + 3.0 * u * d[1]]]);
            s.ret_vertical.push(e.retenida.to_uppercase().contains("RV"));
        }
        if !e.pat.is_empty() {
            let d = rotar(afuera, -std::f64::consts::FRAC_PI_2);
            s.pat.push([p, [p[0] + 2.0 * u * d[0], p[1] + 2.0 * u * d[1]]]);
        }
        if !e.pastoral.is_empty() || n.lamparas > 0.0 {
            let d = if nr > 0 { [-afuera[0], -afuera[1]] } else { afuera };
            let f = [p[0] + 1.5 * u * d[0], p[1] + 1.5 * u * d[1]];
            s.pastorales.push([p, f]);
            s.luminarias.push((f, n.lamparas.max(1.0)));
        }
        if !e.soporte.is_empty() {
            let t = if e.n_soportes > 1.0 { format!("{:.0}x{}", e.n_soportes, e.soporte) } else { e.soporte.clone() };
            s.tipos.push(([p[0] + 0.8 * u, p[1] - 1.6 * u], t));
        }
    }
    s
}

/// Trazo de simbología en planta (coordenadas en m).
#[derive(Clone, Debug, PartialEq)]
pub enum Trazo {
    Linea(Vec<[f64; 2]>),
    Circulo([f64; 2], f64),
    /// Polígono relleno (flechas, fin de circuito).
    Relleno(Vec<[f64; 2]>),
}

/// Capas de la simbología y su color ACI, con la convención de los planos de REDCAD (Perú-DGE): poste,
/// retenida, puesta a tierra y pastoral en rojo; SED en verde; acometidas en amarillo; fin de circuito
/// en magenta.
pub const CAPAS_REDCAD: [(&str, u8); 7] = [
    ("R_POSTE_S", 1),
    ("R_SUBEST", 80),
    ("R_RETENIDA_RS", 1),
    ("R_PTIERRA", 1),
    ("R_PASTORAL", 1),
    ("R_ACOMETIDA", 2),
    ("R_FIN_CIRCUITO", 210),
];
/// Color ACI del conductor de los circuitos 1, 2, 3 y 4 (capas `R_CONDUCTOR_CIRCUITOn` de REDCAD).
pub const COLORES_CIRCUITO: [u8; 4] = [172, 220, 90, 130];

/// RGB de un color ACI de AutoCAD (1–255).
pub fn aci_rgb(aci: u8) -> [u8; 3] {
    const BASICOS: [[u8; 3]; 9] =
        [[255, 0, 0], [255, 255, 0], [0, 255, 0], [0, 255, 255], [0, 0, 255], [255, 0, 255], [255, 255, 255], [128, 128, 128], [192, 192, 192]];
    // 10–249: 24 tonos (de 15° en 15°) × 5 brillos, cada uno pleno y pálido
    const TONOS: [[u8; 3]; 24] = [
        [255, 0, 0], [255, 63, 0], [255, 127, 0], [255, 191, 0], [255, 255, 0], [191, 255, 0], [127, 255, 0], [63, 255, 0],
        [0, 255, 0], [0, 255, 63], [0, 255, 127], [0, 255, 191], [0, 255, 255], [0, 191, 255], [0, 127, 255], [0, 63, 255],
        [0, 0, 255], [63, 0, 255], [127, 0, 255], [191, 0, 255], [255, 0, 255], [255, 0, 191], [255, 0, 127], [255, 0, 63],
    ];
    match aci {
        1..=9 => BASICOS[aci as usize - 1],
        10..=249 => {
            let (t, k) = (TONOS[(aci / 10 - 1) as usize], aci % 10);
            let brillo = [1.0, 0.65, 0.5, 0.3, 0.15][(k / 2) as usize];
            t.map(|c| {
                let c = if k % 2 == 1 { (c as f64 + 255.0) / 2.0 } else { c as f64 };
                (c * brillo).round() as u8
            })
        }
        250..=255 => [[51, 51, 51], [80, 80, 80], [105, 105, 105], [130, 130, 130], [190, 190, 190], [255, 255, 255]][aci as usize - 250],
        _ => [255, 255, 255],
    }
}

/// Circuito (0, 1, 2…) de cada nodo: el orden de los hijos de la SED en la tabla. La SED no tiene.
pub fn circuitos(red: &Red) -> HashMap<String, usize> {
    let raiz = red.nodos.iter().find(|n| n.padre.is_empty()).map(|n| n.nodo.as_str()).unwrap_or("");
    let mut out = HashMap::new();
    for (k, h) in red.nodos.iter().filter(|n| n.padre == raiz && !raiz.is_empty()).enumerate() {
        let mut pila = vec![h.nodo.as_str()];
        while let Some(x) = pila.pop() {
            out.insert(x.to_string(), k);
            pila.extend(red.nodos.iter().filter(|n| n.padre == x).map(|n| n.nodo.as_str()));
        }
    }
    out
}

fn arco(c: [f64; 2], r: f64, desde: f64, hasta: f64) -> Vec<[f64; 2]> {
    (0..=16).map(|k| desde + (hasta - desde) * k as f64 / 16.0).map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()]).collect()
}

fn mas(p: [f64; 2], d: [f64; 2], k: f64) -> [f64; 2] {
    [p[0] + k * d[0], p[1] + k * d[1]]
}

/// Flecha rellena con la punta en `b`, en la dirección `d` (unitaria).
fn flecha(b: [f64; 2], d: [f64; 2], largo: f64, ancho: f64) -> Trazo {
    let base = mas(b, d, -largo);
    let n = [-d[1], d[0]];
    Trazo::Relleno(vec![mas(base, n, ancho), b, mas(base, n, -ancho)])
}

/// Simbología con la forma de los bloques de REDCAD, como trazos por capa (`CAPAS_REDCAD`): poste =
/// círculo (madera con X), SED = triángulo sobre uno o dos postes, retenida inclinada = semicírculo en
/// el anclaje (vertical = barra), puesta a tierra = trazo con tres rayas, pastoral = X con la luminaria
/// en la punta, fin de circuito = triángulo relleno con barra. `u` es el tamaño del símbolo en m.
pub fn trazos_redcad(s: &SimbolosRed, u: f64) -> Vec<(&'static str, Trazo)> {
    let mut t = Vec::new();
    let r = 0.6 * u;
    for &(p, madera) in &s.postes {
        t.push(("R_POSTE_S", Trazo::Circulo(p, r)));
        if madera {
            let k = r * std::f64::consts::FRAC_1_SQRT_2;
            t.push(("R_POSTE_S", Trazo::Linea(vec![[p[0] - k, p[1] - k], [p[0] + k, p[1] + k]])));
            t.push(("R_POSTE_S", Trazo::Linea(vec![[p[0] - k, p[1] + k], [p[0] + k, p[1] - k]])));
        }
    }
    if let Some(p) = s.sed {
        let cs: Vec<[f64; 2]> = if s.sed_postes >= 2 { vec![[p[0] - r, p[1]], [p[0] + r, p[1]]] } else { vec![p] };
        for c in cs {
            t.push(("R_SUBEST", Trazo::Circulo(c, r)));
        }
        let y = p[1] + r;
        t.push(("R_SUBEST", Trazo::Linea(vec![[p[0] - 2.0 * r, y], [p[0] + 2.0 * r, y], [p[0], y + 3.0 * r], [p[0] - 2.0 * r, y]])));
    }
    for (k, &[a, b]) in s.retenidas.iter().enumerate() {
        t.push(("R_RETENIDA_RS", Trazo::Linea(vec![a, b])));
        let Some(d) = unitario([b[0] - a[0], b[1] - a[1]]) else { continue };
        let ang = d[1].atan2(d[0]);
        let ra = 0.45 * u;
        if s.ret_vertical.get(k).copied().unwrap_or(false) {
            t.push(("R_RETENIDA_RS", Trazo::Linea(vec![mas(b, [-d[1], d[0]], ra), mas(b, [-d[1], d[0]], -ra)])));
        } else {
            t.push(("R_RETENIDA_RS", Trazo::Linea(arco(mas(b, d, -ra), ra, ang - std::f64::consts::FRAC_PI_2, ang + std::f64::consts::FRAC_PI_2))));
        }
    }
    for &[a, b] in &s.pat {
        let Some(d) = unitario([b[0] - a[0], b[1] - a[1]]) else { continue };
        let n = [-d[1], d[0]];
        let c0 = mas(a, d, r);
        t.push(("R_PTIERRA", Trazo::Linea(vec![c0, mas(b, d, -0.5 * u)])));
        for (k, w) in [0.6, 0.4, 0.2].iter().enumerate() {
            let c = mas(b, d, (k as f64 - 2.0) * 0.25 * u);
            t.push(("R_PTIERRA", Trazo::Linea(vec![mas(c, n, w * u), mas(c, n, -w * u)])));
        }
    }
    for [a, b] in &s.pastorales {
        let Some(d) = unitario([b[0] - a[0], b[1] - a[1]]) else { continue };
        let rl = 0.3 * u;
        t.push(("R_PASTORAL", Trazo::Linea(vec![mas(*a, d, r), mas(*b, d, -rl)])));
        // la X va entre el borde del poste y la luminaria
        let largo = (b[0] - a[0]).hypot(b[1] - a[1]);
        let m = mas(*a, d, (r + largo - rl) / 2.0);
        let (x1, x2) = (rotar(d, std::f64::consts::FRAC_PI_4), rotar(d, -std::f64::consts::FRAC_PI_4));
        let k = 0.35 * u;
        t.push(("R_PASTORAL", Trazo::Linea(vec![mas(m, x1, -k), mas(m, x1, k)])));
        t.push(("R_PASTORAL", Trazo::Linea(vec![mas(m, x2, -k), mas(m, x2, k)])));
        t.push(("R_PASTORAL", Trazo::Circulo(*b, rl)));
    }
    for &(p, d) in &s.fines {
        let n = [-d[1], d[0]];
        let base = mas(p, d, r + 0.1 * u);
        let punta = mas(base, d, 0.6 * u);
        t.push(("R_FIN_CIRCUITO", Trazo::Relleno(vec![mas(base, n, 0.3 * u), punta, mas(base, n, -0.3 * u)])));
        let barra = mas(punta, d, 0.2 * u);
        t.push(("R_FIN_CIRCUITO", Trazo::Linea(vec![punta, mas(punta, d, 0.3 * u)])));
        t.push(("R_FIN_CIRCUITO", Trazo::Linea(vec![mas(barra, n, 0.6 * u), mas(barra, n, -0.6 * u)])));
    }
    t
}

/// Acometidas como en REDCAD: línea del poste al lote con flecha rellena en el lote (capa R_ACOMETIDA).
/// `lotes` = (nombre, poste, este/norte), p. ej. de `leer_lotes`; los de poste inexistente se omiten.
pub fn trazos_acometidas(red: &Red, lotes: &[(String, String, [f64; 2])], u: f64) -> Vec<(&'static str, Trazo)> {
    let pos: HashMap<&str, [f64; 2]> = red.nodos.iter().filter_map(|n| Some((n.nodo.as_str(), [n.este?, n.norte?]))).collect();
    let mut t = Vec::new();
    for (_, poste, xy) in lotes {
        let Some(&p) = pos.get(poste.as_str()) else { continue };
        let Some(d) = unitario([xy[0] - p[0], xy[1] - p[1]]) else { continue };
        t.push(("R_ACOMETIDA", Trazo::Linea(vec![mas(p, d, 0.6 * u), *xy])));
        t.push(("R_ACOMETIDA", flecha(*xy, d, 0.8 * u, 0.25 * u)));
    }
    t
}

/// Resultado del autodiseño de conductores.
#[derive(Clone, Debug)]
pub struct Autodiseno {
    pub red: Red,
    pub resultado: ResultadoRed,
    /// (nodo, formación anterior, formación nueva) de los tramos que cambiaron.
    pub cambios: Vec<(String, String, String)>,
    pub avisos: Vec<String>,
}

/// Autodiseño de conductores BT (REDCAD no lo tiene: su «autodiseño» distribuye estructuras y\n/// suministros desde los lotes; ver su manual, cap. 6.1): a cada tramo le asigna la formación más
/// chica del catálogo que cumple %ΔV (SP y AP), corriente máxima y pérdidas. «Más chica» =
/// mayor K (Ω/km); solo se cambia entre formaciones con las mismas fases y con o sin hilo de AP.
///
/// 1. Con `desde_minimo`, todos los tramos parten de la más chica de su grupo; si no, de la actual.
/// 2. Mientras haya alertas: corriente → se agranda ese tramo; %ΔV → en el camino a la SED del
///    nodo peor, el tramo cuyo cambio baja más la caída (ΔV_tramo·(1 − K_nuevo/K_actual));
///    pérdidas → el tramo con más pérdidas. Si ninguno se puede agrandar, se avisa y se detiene.
/// 3. Pasada final: se achica cada tramo mientras la red siga cumpliendo (mínimo local).
///
/// La alerta del transformador no depende del conductor y no se corrige.
pub fn autodisenar(red: &Red, desde_minimo: bool) -> Result<Autodiseno, String> {
    // mismo criterio que `calcular`: hay hilo de AP si tiene K o R de AP
    let grupo = |c: &ConductorRed| (c.fases.map(|f| f.round() as i64), c.k_ap_ohm_km.is_some() || c.r_ap_ohm_km.is_some());
    // formaciones por grupo, de la más chica (mayor K) a la más grande
    let escala = |f: &str| -> Vec<(String, f64)> {
        let Some(c) = red.conductores.iter().find(|c| c.formacion == f) else { return Vec::new() };
        let g = grupo(c);
        let mut v: Vec<(String, f64)> = red
            .conductores
            .iter()
            .filter(|x| grupo(x) == g)
            // K como en `calcular`: la de la tabla o r cos φ + x sen φ si está vacía
            .filter_map(|x| Some((x.formacion.clone(), factor_k(x, &red.sistema, red.fp_sp, false)?)))
            .collect();
        v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
        v
    };
    let mut r = red.clone();
    let mut avisos = Vec::new();
    let tramos: Vec<usize> = (0..r.nodos.len()).filter(|&i| !r.nodos[i].padre.is_empty()).collect();
    let escalas: Vec<Vec<(String, f64)>> = r.nodos.iter().map(|n| escala(&n.conductor)).collect();
    for &i in &tramos {
        if escalas[i].is_empty() {
            avisos.push(format!("{}: la formación «{}» no está en el catálogo o no tiene K; no se cambia", r.nodos[i].nodo, r.nodos[i].conductor));
        } else if desde_minimo {
            r.nodos[i].conductor = escalas[i][0].0.clone();
        }
    }
    let pos = |r: &Red, i: usize| escalas[i].iter().position(|x| x.0 == r.nodos[i].conductor);
    let siguiente = |r: &Red, i: usize| pos(r, i).and_then(|p| escalas[i].get(p + 1)).cloned();
    let idx = |r: &Red, nombre: &str| r.nodos.iter().position(|n| n.nodo == nombre);
    let corregibles = |a: &AlertaRed| matches!(a.codigo.as_str(), "DV" | "DV-AP" | "I" | "PERD");
    let limite = 1 + tramos.iter().map(|&i| escalas[i].len()).sum::<usize>();
    let mut res = calcular(&r)?;
    for _ in 0..limite {
        let Some(a) = res.alertas.iter().find(|a| corregibles(a)).cloned() else { break };
        let elegido: Option<usize> = match a.codigo.as_str() {
            "I" => a.elemento.rsplit_once('-').and_then(|(_, n)| idx(&r, n)).filter(|&i| siguiente(&r, i).is_some()),
            "PERD" => res
                .tramos
                .iter()
                .filter_map(|t| Some((idx(&r, &t.nodo)?, t.perdidas_w)))
                .filter(|(i, _)| siguiente(&r, *i).is_some())
                .max_by(|x, y| x.1.partial_cmp(&y.1).unwrap())
                .map(|x| x.0),
            _ => {
                // camino del nodo a la SED
                let mut mejor: Option<(usize, f64)> = None;
                let mut k = idx(&r, &a.elemento);
                while let Some(i) = k.filter(|&i| !r.nodos[i].padre.is_empty()) {
                    if let (Some(t), Some((_, kn)), Some(p)) =
                        (res.tramos.iter().find(|t| t.nodo == r.nodos[i].nodo), siguiente(&r, i), pos(&r, i))
                    {
                        let ganancia = t.dv_tramo_v.abs() * (1.0 - kn / escalas[i][p].1);
                        if mejor.is_none_or(|m| ganancia > m.1) {
                            mejor = Some((i, ganancia));
                        }
                    }
                    k = idx(&r, &r.nodos[i].padre.clone());
                }
                mejor.map(|m| m.0)
            }
        };
        let Some(i) = elegido else {
            avisos.push(format!("No se puede corregir {} ({}): no hay formación mayor en el catálogo", a.elemento, a.detalle));
            break;
        };
        r.nodos[i].conductor = siguiente(&r, i).unwrap().0;
        res = calcular(&r)?;
    }
    let malas = |res: &ResultadoRed| res.alertas.iter().filter(|a| corregibles(a)).count();
    if malas(&res) == 0 {
        // pasada final: achicar mientras cumpla
        for &i in tramos.iter().rev() {
            while let Some(p) = pos(&r, i).filter(|&p| p > 0) {
                let antes = r.nodos[i].conductor.clone();
                r.nodos[i].conductor = escalas[i][p - 1].0.clone();
                let prueba = calcular(&r)?;
                if malas(&prueba) == 0 {
                    res = prueba;
                } else {
                    r.nodos[i].conductor = antes;
                    break;
                }
            }
        }
    }
    avisos.extend(res.alertas.iter().filter(|a| a.codigo == "TR").map(|a| format!("Transformador: {} (no depende del conductor)", a.detalle)));
    let cambios = red
        .nodos
        .iter()
        .zip(&r.nodos)
        .filter(|(a, b)| a.conductor != b.conductor)
        .map(|(a, b)| (a.nodo.clone(), a.conductor.clone(), b.conductor.clone()))
        .collect();
    Ok(Autodiseno { red: r, resultado: res, cambios, avisos })
}

/// Revisión automática del diseño (sin valores normativos): incoherencias de datos que no impiden
/// calcular pero dan un metrado o un plano incompletos. Una observación por línea.
pub fn revisar(red: &Red) -> Vec<String> {
    let mut obs = Vec::new();
    let n = &red.nodos;
    let mut vistos = std::collections::HashSet::new();
    for x in n.iter().filter(|x| !vistos.insert(x.nodo.as_str())) {
        obs.push(format!("{}: nombre de nodo repetido", x.nodo));
    }
    let con_xy = n.iter().filter(|x| x.este.is_some() && x.norte.is_some()).count();
    if con_xy > 0 && con_xy < n.len() {
        for x in n.iter().filter(|x| x.este.is_none() || x.norte.is_none()) {
            obs.push(format!("{}: sin coordenadas (los demás postes sí las tienen; el plano DXF no se genera)", x.nodo));
        }
    }
    for (i, x) in n.iter().enumerate() {
        if let Some(l) = longitud_plano(red, i) {
            if (l - x.longitud_m).abs() > 2.0_f64.max(0.05 * l) {
                obs.push(format!("{}: el vano dice {:.1} m pero las coordenadas dan {:.1} m", x.nodo, x.longitud_m, l));
            }
        }
    }
    let hijos = |nombre: &str| n.iter().filter(|y| y.padre == nombre).count();
    let usa = |f: &dyn Fn(&EstructuraBt) -> bool| n.iter().any(|x| f(&x.estructura));
    if usa(&|e| !e.armado.is_empty()) {
        for x in n.iter().filter(|x| !x.padre.is_empty() && x.estructura.armado.is_empty()) {
            obs.push(format!("{}: sin armado (el metrado queda incompleto)", x.nodo));
        }
    }
    for x in n.iter().filter(|x| x.lamparas > 0.0 && x.estructura.pastoral.is_empty() && usa(&|e| !e.pastoral.is_empty())) {
        obs.push(format!("{}: {} lámpara(s) sin pastoral", x.nodo, x.lamparas));
    }
    if usa(&|e| !e.acometidas.is_empty()) {
        for x in n.iter().filter(|x| x.lotes > 0.0 && (x.estructura.acometidas.len() as f64) < x.lotes) {
            obs.push(format!("{}: {} lote(s) y {} acometida(s)", x.nodo, x.lotes, x.estructura.acometidas.len()));
        }
    }
    if usa(&|e| !e.retenida.is_empty()) {
        for x in n.iter().filter(|x| !x.padre.is_empty() && hijos(&x.nodo) == 0 && x.estructura.retenida.is_empty()) {
            obs.push(format!("{}: fin de línea sin retenida", x.nodo));
        }
    }
    obs
}

/// Parámetros de la autodistribución de la red BT desde los lotes.
#[derive(Clone, Debug)]
pub struct ParamAutodistribucion {
    /// Vano máximo entre postes (m); los tramos más largos se parten con postes intermedios.
    pub vano_max_m: f64,
    /// Distancia máxima lote–poste de una acometida corta y de una larga (m).
    pub acometida_corta_m: f64,
    pub acometida_larga_m: f64,
    /// Formación de conductor de los tramos.
    pub conductor: String,
}

impl Default for ParamAutodistribucion {
    fn default() -> Self {
        // acometidas: longitud de conductor de las láminas 007 (corta, 15 m) y 008 (larga, 30 m) de la
        // DGE RD 023-2003; el vano máximo es un dato de diseño del proyecto
        ParamAutodistribucion { vano_max_m: 50.0, acometida_corta_m: 15.0, acometida_larga_m: 30.0, conductor: String::new() }
    }
}

/// Red BT radial desde los lotes (como la autodistribución de REDCAD): postes que cubren cada lote
/// con una acometida (cobertura voraz), árbol de menor longitud entre postes y SED, y postes
/// intermedios donde el vano supera el máximo. Cada poste lleva sus lotes y acometidas (C/L).
/// ponytail: no sigue calles ni límites de lotes (las líneas pueden cruzar predios); el usuario
/// mueve los postes en el plano. Árbol de Prim O(n²) y cobertura O(n²): bien para cientos de lotes.
pub fn autodistribuir(lotes: &[[f64; 2]], sed: [f64; 2], p: &ParamAutodistribucion) -> Result<Vec<Nodo>, String> {
    if lotes.is_empty() {
        return Err("No hay lotes para distribuir".into());
    }
    if !(p.vano_max_m > 0.0 && p.acometida_larga_m > 0.0) {
        return Err("Vano máximo y acometida larga deben ser positivos".into());
    }
    let d = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    // 1. cobertura: el lote con más lotes sin cubrir a su alcance pasa a ser poste
    let mut sin_cubrir: Vec<usize> = (0..lotes.len()).collect();
    let mut postes: Vec<([f64; 2], Vec<usize>)> = Vec::new();
    while !sin_cubrir.is_empty() {
        let (mejor, cubre) = sin_cubrir
            .iter()
            .map(|&c| (c, sin_cubrir.iter().copied().filter(|&l| d(lotes[c], lotes[l]) <= p.acometida_larga_m).collect::<Vec<_>>()))
            .max_by_key(|x| x.1.len())
            .unwrap();
        // el poste va al centro de sus lotes si desde ahí los sigue alcanzando a todos
        let n = cubre.len() as f64;
        let centro = cubre.iter().fold([0.0, 0.0], |a, &l| [a[0] + lotes[l][0] / n, a[1] + lotes[l][1] / n]);
        let pos = if cubre.iter().all(|&l| d(centro, lotes[l]) <= p.acometida_larga_m) { centro } else { lotes[mejor] };
        sin_cubrir.retain(|l| !cubre.contains(l));
        postes.push((pos, cubre));
    }
    // 2. árbol de menor longitud (Prim) desde la SED
    let mut xy: Vec<[f64; 2]> = vec![sed];
    xy.extend(postes.iter().map(|x| x.0));
    let m = xy.len();
    let mut en = vec![false; m];
    let mut mejor = vec![(f64::INFINITY, 0usize); m];
    en[0] = true;
    for j in 1..m {
        mejor[j] = (d(xy[0], xy[j]), 0);
    }
    let mut padre = vec![usize::MAX; m];
    for _ in 1..m {
        let j = (1..m).filter(|&j| !en[j]).min_by(|&a, &b| mejor[a].0.partial_cmp(&mejor[b].0).unwrap()).unwrap();
        en[j] = true;
        padre[j] = mejor[j].1;
        for k in 1..m {
            if !en[k] && d(xy[j], xy[k]) < mejor[k].0 {
                mejor[k] = (d(xy[j], xy[k]), j);
            }
        }
    }
    // 3. nodos en orden de conexión, con postes intermedios en los vanos largos
    let mut orden: Vec<usize> = vec![0];
    let mut i = 0;
    while i < orden.len() {
        let a = orden[i];
        orden.extend((1..m).filter(|&k| padre[k] == a));
        i += 1;
    }
    let mut nombre = vec![String::new(); m];
    nombre[0] = "SED".into();
    let mut nodos = vec![Nodo { nodo: "SED".into(), este: Some(sed[0]), norte: Some(sed[1]), ..Default::default() }];
    let mut k = 0;
    let mut nuevo = |nodos: &mut Vec<Nodo>, padre: &str, pos: [f64; 2], lotes_n: f64, acometidas: Vec<String>| -> String {
        k += 1;
        let n = format!("P{k:02}");
        let pp = nodos.iter().find(|x| x.nodo == padre).map(|x| [x.este.unwrap(), x.norte.unwrap()]).unwrap();
        let mut e = EstructuraBt::default();
        e.acometidas = acometidas;
        nodos.push(Nodo {
            nodo: n.clone(),
            padre: padre.into(),
            longitud_m: (d(pp, pos) * 100.0).round() / 100.0,
            conductor: p.conductor.clone(),
            lotes: lotes_n,
            este: Some(pos[0]),
            norte: Some(pos[1]),
            estructura: e,
            ..Default::default()
        });
        n
    };
    for &j in orden.iter().skip(1) {
        let (a, b) = (xy[padre[j]], xy[j]);
        let tramos = (d(a, b) / p.vano_max_m).ceil().max(1.0) as usize;
        let mut ant = nombre[padre[j]].clone();
        for t in 1..tramos {
            let f = t as f64 / tramos as f64;
            ant = nuevo(&mut nodos, &ant, [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f], 0.0, Vec::new());
        }
        let cubre = &postes[j - 1].1;
        let acom = cubre.iter().map(|&l| if d(b, lotes[l]) <= p.acometida_corta_m { "C".to_string() } else { "L".to_string() }).collect();
        nombre[j] = nuevo(&mut nodos, &ant, b, cubre.len() as f64, acom);
    }
    Ok(nodos)
}

/// Proyección de `p` sobre el segmento `a–b` (punto más cercano).
fn proyectar(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    [a[0] + t * dx, a[1] + t * dy]
}

/// Red BT radial que sigue las **rutas** dadas (calles o caminos dibujados por el proyectista, p. ej. de un
/// KML), en vez de unir postes en línea recta como [`autodistribuir`]:
/// 1. uniones en T: el extremo de una ruta a < 3 m de otra se inserta en ella como vértice; la SED se
///    inserta en la ruta más cercana;
/// 2. árbol desde la SED (BFS) con postes en los vértices;
/// 3. cada lote al poste más cercano si está a ≤ acometida larga; si no, poste en su proyección sobre la
///    ruta y, si el lote sigue a > acometida larga, extensión de red hasta dejarlo a la acometida corta;
/// 4. postes intermedios donde el vano supera el máximo;
/// 5. poda de ramas sin carga y fusión de postes a < 12 m de su padre si no deja vanos > máximo ni
///    acometidas > larga.
/// Las rutas deben ser solo de BT (un tramo que sea solo de MT no se pasa). Validado en una red rural de
/// 43 viviendas y 3 circuitos (docs/gridcraft.md).
/// ponytail: búsquedas O(postes × lotes) y poda/fusión iterativas O(n²): bien para cientos de lotes.
/// Fases, armados y circuitos quedan para `autodisenar` y el usuario.
pub fn distribuir_en_rutas(rutas: &[Vec<[f64; 2]>], lotes: &[[f64; 2]], sed: [f64; 2], p: &ParamAutodistribucion) -> Result<Vec<Nodo>, String> {
    const UNION_M: f64 = 3.0; // extremo a menos de esto de otra ruta = unión en T
    const FUSION_M: f64 = 12.0; // postes más juntos que esto se fusionan si se puede
    if lotes.is_empty() {
        return Err("No hay lotes para distribuir".into());
    }
    let mut rutas: Vec<Vec<[f64; 2]>> = rutas.iter().filter(|r| r.len() >= 2).cloned().collect();
    if rutas.is_empty() {
        return Err("No hay rutas con al menos dos vértices".into());
    }
    if !(p.vano_max_m > 0.0 && p.acometida_corta_m > 0.0 && p.acometida_larga_m > p.acometida_corta_m) {
        return Err("Vano máximo y acometidas deben ser positivos (corta < larga)".into());
    }
    let d = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    // inserta q0 en la ruta más cercana (salvo `salvo`) si está a < tope; devuelve el vértice usado
    let insertar_en = |rutas: &mut Vec<Vec<[f64; 2]>>, q0: [f64; 2], salvo: usize, tope: f64| -> Option<[f64; 2]> {
        let mut mejor: Option<(f64, usize, usize, [f64; 2])> = None;
        for (r, pl) in rutas.iter().enumerate().filter(|x| x.0 != salvo) {
            for i in 0..pl.len() - 1 {
                let q = proyectar(q0, pl[i], pl[i + 1]);
                if d(q, q0) < tope && mejor.map_or(true, |m| d(q, q0) < m.0) {
                    mejor = Some((d(q, q0), r, i, q));
                }
            }
        }
        let (_, r, i, q) = mejor?;
        let pl = &mut rutas[r];
        Some(if d(q, pl[i]) <= 1.0 {
            pl[i]
        } else if d(q, pl[i + 1]) <= 1.0 {
            pl[i + 1]
        } else {
            pl.insert(i + 1, q);
            q
        })
    };
    for r in 0..rutas.len() {
        for fin in [false, true] {
            let j = if fin { rutas[r].len() - 1 } else { 0 };
            let q0 = rutas[r][j];
            if let Some(q) = insertar_en(&mut rutas, q0, r, UNION_M) {
                rutas[r][j] = q;
            }
        }
    }
    let sed = insertar_en(&mut rutas, sed, usize::MAX, f64::INFINITY).unwrap();
    // grafo de vértices (clave al cm)
    let mut idx: HashMap<(i64, i64), usize> = HashMap::new();
    let mut xy: Vec<[f64; 2]> = Vec::new();
    let mut ady: Vec<Vec<usize>> = Vec::new();
    let mut id = |q: [f64; 2], xy: &mut Vec<[f64; 2]>, ady: &mut Vec<Vec<usize>>| -> usize {
        *idx.entry(((q[0] * 100.0).round() as i64, (q[1] * 100.0).round() as i64)).or_insert_with(|| {
            xy.push(q);
            ady.push(Vec::new());
            xy.len() - 1
        })
    };
    for pl in &rutas {
        for w in pl.windows(2) {
            let (a, b) = (id(w[0], &mut xy, &mut ady), id(w[1], &mut xy, &mut ady));
            if a != b {
                ady[a].push(b);
                ady[b].push(a);
            }
        }
    }
    let s = id(sed, &mut xy, &mut ady);
    // árbol BFS desde la SED; `vivo[v] = false` = poste inexistente o eliminado
    let mut padre: Vec<Option<usize>> = vec![None; xy.len()];
    let mut vivo = vec![false; xy.len()];
    vivo[s] = true;
    let mut cola = std::collections::VecDeque::from([s]);
    while let Some(u) = cola.pop_front() {
        for &v in &ady[u] {
            if !vivo[v] {
                vivo[v] = true;
                padre[v] = Some(u);
                cola.push_back(v);
            }
        }
    }
    // poste nuevo `q` colgado de `de` (si `antes_de` = Some(b), además queda entre padre(b) y b)
    let nuevo = |xy: &mut Vec<[f64; 2]>, padre: &mut Vec<Option<usize>>, vivo: &mut Vec<bool>, q: [f64; 2], de: Option<usize>, antes_de: Option<usize>| -> usize {
        xy.push(q);
        padre.push(de);
        vivo.push(true);
        let k = xy.len() - 1;
        if let Some(b) = antes_de {
            padre[b] = Some(k);
        }
        k
    };
    let cercano = |xy: &[[f64; 2]], vivo: &[bool], q: [f64; 2]| (0..xy.len()).filter(|&v| vivo[v]).min_by(|&a, &b| d(xy[a], q).total_cmp(&d(xy[b], q))).unwrap();
    for &l in lotes {
        if d(xy[cercano(&xy, &vivo, l)], l) <= p.acometida_larga_m {
            continue;
        }
        let dq = |v: usize| d(proyectar(l, xy[padre[v].unwrap()], xy[v]), l);
        let Some(b) = (0..xy.len()).filter(|&v| vivo[v] && padre[v].is_some()).min_by(|&x, &y| dq(x).total_cmp(&dq(y))) else {
            continue; // red de un solo poste: el lote queda fuera de alcance (error abajo)
        };
        let a = padre[b].unwrap();
        let q = proyectar(l, xy[a], xy[b]);
        let k = if d(q, xy[b]) < 0.01 {
            b
        } else if d(q, xy[a]) < 0.01 {
            a
        } else {
            nuevo(&mut xy, &mut padre, &mut vivo, q, Some(a), Some(b))
        };
        if d(q, l) > p.acometida_larga_m {
            let f = (d(q, l) - p.acometida_corta_m) / d(q, l);
            nuevo(&mut xy, &mut padre, &mut vivo, [q[0] + (l[0] - q[0]) * f, q[1] + (l[1] - q[1]) * f], Some(k), None);
        }
    }
    // postes intermedios en los vanos largos
    for b in 0..xy.len() {
        let Some(a) = padre[b].filter(|_| vivo[b]) else { continue };
        let (pa, pb) = (xy[a], xy[b]);
        let n = (d(pa, pb) / p.vano_max_m - 1e-9).ceil() as usize;
        for t in (1..n).rev() {
            let f = t as f64 / n as f64;
            let de = padre[b];
            nuevo(&mut xy, &mut padre, &mut vivo, [pa[0] + (pb[0] - pa[0]) * f, pa[1] + (pb[1] - pa[1]) * f], de, Some(b));
        }
    }
    // poda de ramas sin carga y fusión de postes muy juntos, hasta que no cambie nada
    let asignar = |xy: &[[f64; 2]], vivo: &[bool]| lotes.iter().map(|&l| cercano(xy, vivo, l)).collect::<Vec<_>>();
    loop {
        let acom = asignar(&xy, &vivo);
        let con_hijos: Vec<bool> = (0..xy.len()).map(|v| (0..xy.len()).any(|w| vivo[w] && padre[w] == Some(v))).collect();
        let hojas: Vec<usize> = (0..xy.len()).filter(|&v| vivo[v] && v != s && !con_hijos[v] && !acom.contains(&v)).collect();
        if !hojas.is_empty() {
            hojas.iter().for_each(|&v| vivo[v] = false);
            continue;
        }
        let fusion = (0..xy.len()).find(|&v| {
            let Some(pa) = padre[v].filter(|_| vivo[v]) else { return false };
            d(xy[pa], xy[v]) < FUSION_M
                && lotes.iter().zip(&acom).all(|(&l, &k)| k != v || d(l, xy[pa]) <= p.acometida_larga_m)
                && (0..xy.len()).all(|w| !vivo[w] || padre[w] != Some(v) || d(xy[w], xy[pa]) <= p.vano_max_m)
        });
        let Some(v) = fusion else { break };
        let pa = padre[v];
        padre.iter_mut().filter(|w| **w == Some(v)).for_each(|w| *w = pa);
        vivo[v] = false;
    }
    let acom = asignar(&xy, &vivo);
    if let Some(i) = (0..lotes.len()).find(|&i| d(lotes[i], xy[acom[i]]) > p.acometida_larga_m + 1e-6) {
        return Err(format!("El lote {} queda a más de {} m de la red", i + 1, p.acometida_larga_m));
    }
    // nodos en orden BFS desde la SED, con sus lotes y acometidas (C/L)
    let nodo = |v: usize, nombre: String, pa: Option<(usize, String)>| {
        let mias: Vec<usize> = (0..lotes.len()).filter(|&i| acom[i] == v).collect();
        let mut e = EstructuraBt::default();
        e.acometidas = mias.iter().map(|&i| if d(lotes[i], xy[v]) <= p.acometida_corta_m { "C" } else { "L" }.to_string()).collect();
        Nodo {
            nodo: nombre,
            longitud_m: pa.as_ref().map_or(0.0, |(u, _)| (d(xy[*u], xy[v]) * 100.0).round() / 100.0),
            padre: pa.map(|x| x.1).unwrap_or_default(),
            conductor: if v == s { String::new() } else { p.conductor.clone() },
            lotes: mias.len() as f64,
            este: Some(xy[v][0]),
            norte: Some(xy[v][1]),
            estructura: e,
            ..Default::default()
        }
    };
    let mut nombre: HashMap<usize, String> = HashMap::from([(s, "SED".to_string())]);
    let mut nodos = vec![nodo(s, "SED".into(), None)];
    let mut cola = std::collections::VecDeque::from([s]);
    while let Some(u) = cola.pop_front() {
        for v in (0..xy.len()).filter(|&v| vivo[v] && padre[v] == Some(u)) {
            let n = format!("P{:02}", nodos.len());
            nodos.push(nodo(v, n.clone(), Some((u, nombre[&u].clone()))));
            nombre.insert(v, n);
            cola.push_back(v);
        }
    }
    Ok(nodos)
}
