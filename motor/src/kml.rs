//! Exportación a KML (Google Earth, «Ver en Planeta» de TOPOMAGIC) y de puntos a CSV.
//! Las coordenadas del proyecto (UTM) se convierten a geográficas WGS84 de la zona del proyecto.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::utm::utm_a_geograficas;

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Documento KML en construcción.
pub struct Kml {
    nombre: String,
    zona: String,
    cuerpo: String,
}

impl Kml {
    pub fn nuevo(nombre: &str, zona_utm: &str) -> Self {
        Kml { nombre: nombre.into(), zona: zona_utm.into(), cuerpo: String::new() }
    }

    fn coords(&self, xy: &[[f64; 2]]) -> Result<String, String> {
        let mut s = String::new();
        for p in xy {
            let (lon, lat) = utm_a_geograficas(p[0], p[1], &self.zona)?;
            let _ = write!(s, "{lon:.8},{lat:.8},0 ");
        }
        Ok(s.trim_end().to_string())
    }

    /// Línea (eje, tramo de red) con color `aabbggrr` de KML y ancho en píxeles.
    pub fn linea(&mut self, nombre: &str, xy: &[[f64; 2]], color: &str, ancho: f64) -> Result<(), String> {
        let c = self.coords(xy)?;
        let _ = write!(
            self.cuerpo,
            "<Placemark><name>{}</name><Style><LineStyle><color>{color}</color><width>{ancho}</width></LineStyle></Style>\
             <LineString><tessellate>1</tessellate><coordinates>{c}</coordinates></LineString></Placemark>\n",
            xml(nombre)
        );
        Ok(())
    }

    pub fn punto(&mut self, nombre: &str, xy: [f64; 2], descripcion: &str) -> Result<(), String> {
        let c = self.coords(&[xy])?;
        let _ = write!(
            self.cuerpo,
            "<Placemark><name>{}</name><description>{}</description><Point><coordinates>{c}</coordinates></Point></Placemark>\n",
            xml(nombre),
            xml(descripcion)
        );
        Ok(())
    }

    /// Polígono cerrado (predio).
    pub fn poligono(&mut self, nombre: &str, xy: &[[f64; 2]]) -> Result<(), String> {
        let mut v = xy.to_vec();
        if v.first() != v.last() {
            v.push(v[0]);
        }
        let c = self.coords(&v)?;
        let _ = write!(
            self.cuerpo,
            "<Placemark><name>{}</name><Style><PolyStyle><color>4dc87832</color></PolyStyle></Style>\
             <Polygon><outerBoundaryIs><LinearRing><coordinates>{c}</coordinates></LinearRing></outerBoundaryIs></Polygon></Placemark>\n",
            xml(nombre)
        );
        Ok(())
    }

    pub fn texto(&self) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<kml xmlns=\"http://www.opengis.net/kml/2.2\"><Document><name>{}</name>\n{}</Document></kml>\n",
            xml(&self.nombre),
            self.cuerpo
        )
    }

    pub fn guardar(&self, ruta: &Path) -> Result<PathBuf, String> {
        std::fs::write(ruta, self.texto()).map_err(|e| format!("{}: {e}", ruta.display()))?;
        Ok(ruta.to_path_buf())
    }
}

/// Puntos topográficos a CSV (punto, este, norte, cota, descripcion), legible por «Importar puntos».
pub fn escribir_puntos_csv(ruta: &Path, pts: &[crate::entrada::Punto]) -> Result<PathBuf, String> {
    let mut w = csv::Writer::from_path(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    let err = |e: csv::Error| e.to_string();
    w.write_record(["punto", "este", "norte", "cota", "descripcion"]).map_err(err)?;
    for p in pts {
        w.write_record([p.punto.clone(), p.este.to_string(), p.norte.to_string(), p.cota.to_string(), p.descripcion.clone()]).map_err(err)?;
    }
    w.flush().map_err(|e| e.to_string())?;
    Ok(ruta.to_path_buf())
}

/// Perfil a `.tpg` de importación de REDLIN/TOPOMAGIC (formato 2 del manual de REDLIN, §4.2.2;
/// encabezado como su ejemplo `TPG_formato_2.tpg`): tabulado, latin-1, CRLF. Ángulo = deflexión en el
/// vértice en grados, + a la izquierda; etiqueta `v<nombre>` en vértices y `-` en el resto. Se omiten
/// los puntos (no vértices) a menos de 1 cm del anterior.
pub fn escribir_tpg(ruta: &Path, p: &crate::geo::Perfil) -> Result<PathBuf, String> {
    let n = p.progresiva.len();
    if n < 2 {
        return Err("El perfil necesita al menos 2 puntos".into());
    }
    let es_v = |i: usize| i == 0 || i == n - 1 || p.tipo[i] == crate::geo::VERTICE;
    let iv: Vec<usize> = (0..n).filter(|&i| es_v(i)).collect();
    let az = |a: usize, b: usize| (p.este[b] - p.este[a]).atan2(p.norte[b] - p.norte[a]).to_degrees();
    let mut ang = vec![0.0; n];
    for k in 1..iv.len().saturating_sub(1) {
        let d = az(iv[k], iv[k + 1]) - az(iv[k - 1], iv[k]);
        ang[iv[k]] = -((d + 180.0).rem_euclid(360.0) - 180.0);
    }
    let mut s = String::from("Acumulada(m)\tCota(m)\tAtributo\tAngulo(\u{b0}g)\tEtiqueta\tTerreno\tTip. Terreno\r\n");
    let mut ult = f64::NEG_INFINITY;
    for i in 0..n {
        if !es_v(i) && p.progresiva[i] - ult < 0.01 {
            continue;
        }
        ult = p.progresiva[i];
        let et = match iv.iter().position(|&j| j == i) {
            Some(k) => format!("vV{:02}", k + 1),
            None => "-".into(),
        };
        s += &format!("{:.4}\t{:.4}\t0\t{:.8}\t{et}\t0\t\r\n", p.progresiva[i], p.cota[i], ang[i]);
    }
    // latin-1: el único carácter no ASCII es «°»
    let bytes: Vec<u8> = s.chars().map(|c| c as u32 as u8).collect();
    std::fs::write(ruta, bytes).map_err(|e| format!("{}: {e}", ruta.display()))?;
    Ok(ruta.to_path_buf())
}
