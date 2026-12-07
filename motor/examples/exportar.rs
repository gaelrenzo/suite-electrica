//! Exportación sin interfaz: abre un proyecto `.sel`, calcula la línea y escribe las mismas salidas
//! que los botones «Exportar» de TopoCraft y LineCraft.
//!
//! cargo run --release --example exportar -- <proyecto.sel> <carpeta> [--perfil RLT.xls|.tpg] [--estructuras lista.txt] [--puntos-planta nube.csv]
//! cargo run --release --example exportar -- <red.json> <carpeta>   (GridCraft: caida_tension.xlsx y .csv y plano_red.dxf, como «Exportar…»)
//!
//! `--perfil` importa el perfil (como «Importar perfil (RLT/TPG)…»); `--estructuras` fija las estructuras
//! con una lista `progresiva[;tipo[;armado[;EDS[;poste[;altura_amarre_m]]]]]` (como «Estructuras en progresivas…»). El proyecto
//! y se asignan los armados vacíos y los postes (como «Asignar armados y postes»). El proyecto
//! resultante se guarda en `<carpeta>/proyecto.sel`.
use std::path::PathBuf;

use suite_motor::documento::Documento;
use suite_motor::{dxf, kml, pdf, salidas};

fn main() {
    if let Err(e) = correr() {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

fn correr() -> Result<(), String> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let opcion = |n: &str| a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).map(PathBuf::from);
    let (Some(sel), Some(dir)) = (a.first().map(PathBuf::from), a.get(1).map(PathBuf::from)) else {
        return Err("uso: exportar <proyecto.sel> <carpeta> [--perfil archivo] [--estructuras lista.txt]".into());
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if sel.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        return exportar_red(&sel, &dir);
    }
    let mut doc = Documento::abrir(&sel)?;
    if let Some(p) = opcion("--perfil") {
        doc.importar_perfil(&p, None)?;
    }
    if let Some(l) = opcion("--estructuras") {
        let n = doc.fijar_estructuras(&std::fs::read_to_string(&l).map_err(|e| e.to_string())?)?;
        println!("estructuras fijadas: {n}");
        // campos 5 y 6 opcionales de la lista: poste y altura de amarre (m), para respetar un diseño dado
        for linea in std::fs::read_to_string(&l).map_err(|e| e.to_string())?.lines().filter(|x| !x.trim_start().starts_with('#')) {
            let c: Vec<&str> = linea.split(|ch| ch == ';' || ch == '\t').map(str::trim).collect();
            let Some(s) = c.first().and_then(|x| x.replace(',', ".").parse::<f64>().ok()) else { continue };
            let Some(i) = doc.estructuras.iter().position(|e| (e.progresiva_m - s).abs() < 1e-2) else { continue };
            for (k, campo) in [(4, "poste"), (5, "altura_amarre_m")] {
                if let Some(v) = c.get(k).filter(|v| !v.is_empty()) {
                    doc.cambiar_estructura(i, campo, v)?;
                }
            }
        }
        doc.asignar_catalogos(true)?; // armados vacíos y postes (por MRN), como el botón de la app
    }
    let c = match doc.calcular() {
        Ok(c) => c,
        Err(e) => {
            // diagnóstico: tramos del perfil sin cota (fuera del TIN)
            if let Some(p) = doc.topografia().ok().and_then(|t| t.perfil.clone()) {
                let nan: Vec<f64> = (0..p.progresiva.len()).filter(|&i| p.cota[i].is_nan()).map(|i| p.progresiva[i]).collect();
                if let (Some(a), Some(b)) = (nan.first(), nan.last()) {
                    eprintln!("perfil sin cota en {} estaciones, de {a:.2} a {b:.2} m (largo {:.2} m)", nan.len(), p.longitud());
                }
            }
            return Err(e);
        }
    };
    let (r, p) = (&c.resultado, &c.proyecto);
    let caj = |titulo: &str, lamina: &str, nota: &str| dxf::Cajetin {
        proyecto: doc.nombre.clone(),
        titulo: titulo.into(),
        autor: doc.autor.clone(),
        lamina: lamina.into(),
        nota: nota.into(),
    };
    let mut out: Vec<PathBuf> = Vec::new();
    let mut d = dxf::construir_perfil_linea(r, p, 10.0);
    dxf::aplicar_lamina(&mut d, &caj("PERFIL LONGITUDINAL Y UBICACIÓN DE ESTRUCTURAS", "PP-01", "EXAG. V 10x"), None)?;
    out.push(d.guardar(&dir.join("perfil_linea.dxf"))?);
    out.push(salidas::escribir_excel(&dir.join("planilla_estructuras.xlsx"), &salidas::tablas_linea(r, p, &c.extras()))?);
    out.push(pdf::memoria_pdf(&dir.join("memoria_calculo.pdf"), r, p, &c.extras())?);
    let est: Vec<(String, f64, String)> = r.estructuras.iter().map(|e| (e.codigo(), e.progresiva, e.armado.clone())).collect();
    let (eq, mayor, eje) = (doc.topo.equidistancia, doc.topo.mayor_cada, doc.eje.clone());
    let (nombre, zona) = (doc.nombre.clone(), doc.zona_utm.clone());
    let c_plano = caj("PLANO TOPOGRÁFICO Y TRAZO DE LA LÍNEA", "PT-01", "");
    // curvas de nivel de la planta: de una nube aparte (--puntos-planta, p. ej. DEM del corredor) o del
    // proyecto. Sin puntos ni caras del TIN: en una planta general solo tapan el trazo.
    let curvas = match opcion("--puntos-planta") {
        Some(f) => {
            let mut d2 = doc.clone();
            d2.importar_puntos(&f)?;
            d2.topo.max_lado = Some(60.0); // ponytail: lado máx. fijo para un DEM de ~30 m; otra malla pide otro valor
            d2.topografia()?.curvas.clone()
        }
        None => doc.topografia()?.curvas.clone(),
    };
    // texto ~2,5 mm en la lámina: tamaño según la extensión del trazo
    let h = eje.as_deref().map_or(1.0, |e| {
        let (xs, ys): (Vec<f64>, Vec<f64>) = e.iter().map(|q| (q[0], q[1])).unzip();
        let span = |v: &[f64]| v.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - v.iter().cloned().fold(f64::INFINITY, f64::min);
        span(&xs).max(span(&ys)) / 350.0
    });
    let mut d = dxf::construir_plano_topo(&[], None, &curvas, eq, mayor, eje.as_deref(), h);
    if let Some(e) = &eje {
        // estructuras sobre el trazo en planta
        d.capa("ESTRUCTURAS", 1);
        for (n, s, _) in &est {
            let q = suite_motor::geo::punto_en_progresiva(e, *s);
            d.circulo("ESTRUCTURAS", q, 0.4 * h);
            d.texto("ESTRUCTURAS", [q[0] + 0.6 * h, q[1] + 0.6 * h], h, 0.0, n);
        }
    }
    let t = doc.topografia()?;
    dxf::aplicar_lamina(&mut d, &c_plano, None)?;
    out.push(d.guardar(&dir.join("plano_planta.dxf"))?);
    if let Some(pf) = &t.perfil {
        out.push(kml::escribir_tpg(&dir.join("perfil_redlin.tpg"), pf)?);
    }
    if let Some(e) = &eje {
        let mut k = kml::Kml::nuevo(&nombre, &zona);
        k.linea("Eje", e, "ff0000ff", 3.0)?;
        for (n, s, arm) in &est {
            k.punto(n, suite_motor::geo::punto_en_progresiva(e, *s), arm)?;
        }
        out.push(k.guardar(&dir.join("linea.kml"))?);
    }
    out.push(doc.guardar(Some(&dir.join("proyecto.sel")))?);
    println!("{} estructuras, {} tramos, cumple: {}", r.estructuras.len(), r.tramos.len(), c.cumple());
    for a in c.alertas.iter().take(15) {
        println!("  alerta: {a:?}");
    }
    for s in &r.avisos {
        println!("  aviso: {s}");
    }
    for o in &out {
        println!("{}", o.display());
    }
    Ok(())
}

/// Red BT (red.json): mismo cálculo que GridCraft; tablas en Excel y los tramos en CSV, resumen por pantalla.
fn exportar_red(ruta: &std::path::Path, dir: &std::path::Path) -> Result<(), String> {
    let rd = suite_motor::red::cargar(ruta)?;
    let r = suite_motor::red::calcular(&rd)?;
    salidas::escribir_excel(&dir.join("caida_tension.xlsx"), &salidas::tablas_red_con_metrado(&rd, &r))?;
    // plano en planta con la simbología de REDCAD y las acometidas (lotes.csv), como «Exportar…»
    if let Some(mut d) = dxf::construir_plano_red(&rd, &r, 2.0)? {
        dxf::simbologia_red(&mut d, &rd, 2.0, &suite_motor::red::leer_lotes(ruta)?);
        d.guardar(&dir.join("plano_red.dxf"))?;
    }
    let mut w = csv::Writer::from_path(dir.join("caida_tension.csv")).map_err(|e| e.to_string())?;
    w.write_record(["nodo", "padre", "formacion", "longitud_m", "p_acum_kw", "i_a", "dv_tramo_v", "dv_pct"]).map_err(|e| e.to_string())?;
    for t in &r.tramos {
        let f = |x: f64| x.to_string();
        w.write_record([t.nodo.clone(), t.padre.clone(), t.formacion.clone(), f(t.longitud_m), f(t.p_acum_kw), f(t.i_a), f(t.dv_tramo_v), f(t.dv_pct)])
            .map_err(|e| e.to_string())?;
    }
    w.flush().map_err(|e| e.to_string())?;
    for (k, v) in &r.resumen {
        println!("{k}: {v}");
    }
    for a in &r.alertas {
        println!("ALERTA: {a:?}");
    }
    Ok(())
}
