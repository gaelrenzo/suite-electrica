//! Pestaña GridCraft: la red se dibuja y edita en planta (como en REDCAD) y se calcula en el
//! mismo plano. Herramientas: seleccionar/mover (el vano se ajusta a las coordenadas), agregar
//! poste (cuelga del seleccionado), eliminar. Mayús+clic arma una selección múltiple para
//! asignar la misma estructura a varios postes. Fondo: un DXF y/o la topografía del proyecto.

use std::path::{Path, PathBuf};

use eframe::egui;
use egui_plot::{Legend, Line, Plot, PlotPoint, PlotPoints, Points, Text};
use suite_motor::red::{self, asignar_estructura, simbolos_red, longitud_plano, CampoEstructura, ConductorRed, EstructuraBt, Nodo, Red, ResultadoRed};
use suite_motor::salidas::{escribir_excel, tabla_cimentaciones, tablas_red_con_metrado, Tabla};
use suite_motor::dxf;

use crate::{abrir_externo, elegir_carpeta, num, ver_tabla, App};

const PLANTILLAS: [(&str, &str); 4] = [
    ("red.json", include_str!("../../../data/plantillas/red_proyecto.json")),
    ("nodos.csv", include_str!("../../../data/plantillas/red_nodos.csv")),
    ("conductores_bt.csv", include_str!("../../../data/plantillas/conductores_bt.csv")),
    (suite_motor::cimentacion::ARCHIVO, suite_motor::cimentacion::PLANTILLA),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    Seleccionar,
    Agregar,
    Eliminar,
    Medir,
}

pub struct EstadoRed {
    pub ruta: Option<PathBuf>,
    pub red: Option<Red>,
    pub resultado: Option<ResultadoRed>,
    tablas: Vec<Tabla>,
    resumen: String,
    hoja: usize,
    sel: Option<usize>,
    /// Selección múltiple (Mayús+clic), ordenada y sin repetidos.
    multi: Vec<usize>,
    modelo: EstructuraBt,
    campos: [bool; 8],
    modo: Modo,
    arrastre: Option<usize>,
    mover_con_raton: bool,
    fondo: Vec<Vec<[f64; 2]>>,
    /// Lotes de `lotes.csv` (nombre, poste, este/norte): acometidas dibujadas.
    lotes: Vec<(String, String, [f64; 2])>,
    ver_topo: bool,
    ver_simbolos: bool,
    capas: Capas,
    autodist: Option<red::ParamAutodistribucion>,
    /// Primer punto de la medición en curso.
    medir_desde: Option<[f64; 2]>,
    conductor_nuevo: String,
    obsoleto: bool,
    pila: Vec<Vec<Nodo>>,
    /// Estados deshechos, para rehacer (se vacía con cada edición nueva).
    rehacer: Vec<Vec<Nodo>>,
    pub modificado: bool,
}

impl Default for EstadoRed {
    fn default() -> Self {
        EstadoRed {
            ruta: None,
            red: None,
            resultado: None,
            tablas: Vec::new(),
            resumen: String::new(),
            hoja: 0,
            sel: None,
            multi: Vec::new(),
            modelo: EstructuraBt::default(),
            campos: [false; 8],
            modo: Modo::Seleccionar,
            arrastre: None,
            mover_con_raton: true,
            fondo: Vec::new(),
            lotes: Vec::new(),
            ver_topo: true,
            ver_simbolos: true,
            capas: Capas::default(),
            autodist: None,
            medir_desde: None,
            conductor_nuevo: String::new(),
            obsoleto: false,
            pila: Vec::new(),
            rehacer: Vec::new(),
            modificado: false,
        }
    }
}

impl EstadoRed {
    fn apilar(&mut self) {
        if let Some(r) = &self.red {
            self.pila.push(r.nodos.clone());
            if self.pila.len() > 100 {
                self.pila.remove(0);
            }
        }
        self.rehacer.clear();
        self.obsoleto = true;
        self.modificado = true;
    }

    fn deshacer(&mut self) {
        if let (Some(r), Some(n)) = (&mut self.red, self.pila.pop()) {
            self.rehacer.push(std::mem::replace(&mut r.nodos, n));
            self.sel = None;
            self.multi.clear();
            self.obsoleto = true;
        }
    }

    fn rehacer(&mut self) {
        if let (Some(r), Some(n)) = (&mut self.red, self.rehacer.pop()) {
            self.pila.push(std::mem::replace(&mut r.nodos, n));
            self.sel = None;
            self.multi.clear();
            self.obsoleto = true;
            self.modificado = true;
        }
    }

    pub fn abrir(&mut self, ruta: &Path) -> Result<(), String> {
        let origen = ruta.to_path_buf();
        let importada;
        let ruta = match std::fs::read(ruta) {
            Ok(b) if suite_motor::esolutions::es_redcad(&b) => {
                importada = importar_redcad(ruta, &b)?;
                importada.as_path()
            }
            _ => ruta,
        };
        // catastro de fondo: `fondo.dxf` junto a la red (o junto al .red importado) se carga solo
        if let Some(f) = [ruta.with_file_name("fondo.dxf"), origen.with_file_name("fondo.dxf")].into_iter().find(|f| f.exists()) {
            self.fondo = suite_motor::entrada::lineas_dxf(&f)?;
        }
        let r = red::cargar(ruta)?;
        self.lotes = red::leer_lotes(ruta)?;
        self.conductor_nuevo = r.conductores.first().map(|c| c.formacion.clone()).unwrap_or_default();
        self.red = Some(r);
        self.ruta = Some(ruta.to_path_buf());
        self.resultado = None;
        self.tablas.clear();
        self.sel = None;
        self.multi.clear();
        self.pila.clear();
        self.rehacer.clear();
        self.modificado = false;
        self.calcular().map(|_| ())
    }

    pub fn calcular(&mut self) -> Result<String, String> {
        let rd = self.red.as_ref().ok_or("Abra o cree una red")?;
        let r = red::calcular(rd)?;
        let g = |k: &str| r.resumen.iter().find(|x| x.0 == k).map_or(f64::NAN, |x| x.1);
        self.resumen = format!(
            "{} — %ΔV máx. {:.2} %, M.D. {:.2} kW, pérdidas {:.2} %, {} alerta(s)",
            if r.alertas.is_empty() { "CUMPLE" } else { "NO CUMPLE" },
            g("%ΔV máx."),
            g("M.D. total (kW)"),
            g("Pérdidas (% M.D.)"),
            r.alertas.len()
        );
        self.tablas = tablas_red_con_metrado(rd, &r);
        if let Some((filas, avisos)) = cimentaciones_red(rd, self.ruta.as_deref())? {
            self.tablas.push(tabla_cimentaciones(&filas, &avisos));
        }
        self.hoja = self.hoja.min(self.tablas.len().saturating_sub(1));
        self.resultado = Some(r);
        self.obsoleto = false;
        Ok(self.resumen.clone())
    }

    pub fn guardar(&mut self) -> Result<PathBuf, String> {
        let (rd, ruta) = (self.red.as_ref().ok_or("No hay red")?, self.ruta.clone().ok_or("Sin archivo")?);
        red::guardar(rd, &ruta)?;
        self.modificado = false;
        Ok(ruta)
    }

    pub fn exportar(&self, c: &Path, zona: &str) -> Result<Vec<PathBuf>, String> {
        let (rd, r) = (self.red.as_ref().ok_or("No hay red")?, self.resultado.as_ref().ok_or("Calcule primero")?);
        let mut out = vec![escribir_excel(&c.join("caida_tension.xlsx"), &self.tablas)?];
        if let Some(mut d) = dxf::construir_plano_red(rd, r, 2.0)? {
            dxf::simbologia_red(&mut d, rd, 2.0, &self.lotes);
            let caj = dxf::Cajetin {
                proyecto: rd.nombre.clone(),
                titulo: "RED SECUNDARIA - CAÍDA DE TENSIÓN".into(),
                lamina: "RS-01".into(),
                ..Default::default()
            };
            dxf::aplicar_lamina(&mut d, &caj, self.ruta.as_deref().and_then(Path::parent))?;
            out.push(d.guardar(&c.join("plano_red.dxf"))?);
            // KML (Google Earth) en la zona UTM del proyecto
            let mut k = suite_motor::kml::Kml::nuevo(&rd.nombre, zona);
            let xy = |n: &str| rd.nodos.iter().find(|x| x.nodo == n).and_then(|x| Some([x.este?, x.norte?]));
            for t in &r.tramos {
                if let (Some(a), Some(b)) = (xy(&t.padre), xy(&t.nodo)) {
                    k.linea(&format!("{} {:.0} m", t.formacion, t.longitud_m), &[a, b], "ff00a5ff", 2.0)?;
                }
            }
            for n in &rd.nodos {
                if let (Some(e), Some(no)) = (n.este, n.norte) {
                    k.punto(&n.nodo, [e, no], &n.estructura.armado)?;
                }
            }
            out.push(k.guardar(&c.join("red.kml"))?);
        }
        Ok(out)
    }
}

/// Metrado de cimentaciones de la red con `cimentaciones.csv` de la carpeta de `red.json`
/// (`None` si no hay archivo o la red no tiene soportes).
pub fn cimentaciones_red(rd: &Red, ruta: Option<&Path>) -> Result<Option<(Vec<suite_motor::cimentacion::FilaCimentacion>, Vec<String>)>, String> {
    let Some(tabla) = ruta.map(suite_motor::cimentacion::cargar_junto).transpose()?.flatten() else { return Ok(None) };
    let postes: Vec<(String, f64)> = red::metrado(rd).into_iter().filter(|f| f.item == "Soporte").map(|f| (f.codigo, f.cantidad)).collect();
    if postes.is_empty() {
        return Ok(None);
    }
    Ok(Some(suite_motor::cimentacion::metrado(&postes, &tabla)))
}

/// Red primaria (MT): mismo motor que la secundaria, con cargas por subestación y conductores AAAC.
const PLANTILLAS_MT: [(&str, &str); 4] = [
    ("red.json", include_str!("../../../data/plantillas/red_mt_proyecto.json")),
    ("nodos.csv", include_str!("../../../data/plantillas/red_mt_nodos.csv")),
    ("conductores_mt.csv", include_str!("../../../data/plantillas/conductores_mt.csv")),
    (suite_motor::cimentacion::ARCHIVO, suite_motor::cimentacion::PLANTILLA),
];

pub fn crear(carpeta: &Path, mt: bool) -> Result<PathBuf, String> {
    std::fs::create_dir_all(carpeta).map_err(|e| e.to_string())?;
    for (n, t) in if mt { PLANTILLAS_MT } else { PLANTILLAS } {
        let r = carpeta.join(n);
        if !r.exists() {
            std::fs::write(&r, t).map_err(|e| format!("{}: {e}", r.display()))?;
        }
    }
    Ok(carpeta.join("red.json"))
}

/// Importa un `.red` de REDCAD a la carpeta `<nombre>_gridcraft` junto al original (que no se
/// toca) y devuelve su `red.json`. Con varias subestaciones, la 2.ª en adelante van en
/// `red_SED<k>.json` + `nodos_SED<k>.csv`. Si la carpeta ya tiene `red.json` se abre esa, sin
/// reimportar, para no perder lo editado.
pub fn importar_redcad(origen: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    use suite_motor::esolutions as es;
    let nombre = origen.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let stem = origen.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "red".into());
    let carpeta = origen.with_file_name(format!("{stem}_gridcraft"));
    let json = carpeta.join("red.json");
    if json.exists() {
        return Ok(json);
    }
    let rc = es::leer_redcad(bytes)?;
    crear(&carpeta, false)?;
    let escribir = |n: &str, t: &str| std::fs::write(carpeta.join(n), t).map_err(|e| e.to_string());
    let cond_csv = std::fs::read_to_string(carpeta.join("conductores_bt.csv")).map_err(|e| e.to_string())?;
    let (_, conductores) = red::leer_tablas("nodo,padre\nA,\n", &cond_csv)?;
    let conductor = conductores.first().map(|c| c.formacion.clone()).ok_or("catálogo de conductores vacío")?;
    let redes = es::redes_bt(&rc.tramos, &rc.seds);
    let todos: Vec<es::TramoRedcad> = redes.iter().flat_map(|r| r.1.iter().cloned()).collect();
    if let Some(c) = es::conductores_csv(&rc, &todos, &nombre) {
        escribir("conductores_bt.csv", &c)?;
    }
    let plantilla = std::fs::read_to_string(&json).map_err(|e| e.to_string())?;
    for (k, (sed, tramos)) in redes.iter().enumerate() {
        let suf = if k == 0 { String::new() } else { format!("_SED{}", k + 1) };
        let csv = es::nodos_csv(&rc, tramos, &conductor)?;
        escribir(&format!("nodos{suf}.csv"), &csv)?;
        let mut cfg: serde_json::Value = serde_json::from_str(&plantilla).map_err(|e| e.to_string())?;
        cfg["nombre"] = match sed {
            _ if redes.len() == 1 => stem.clone(),
            Some(i) => format!("{stem} - S.E. N° {:02}", i + 1),
            None => format!("{stem} - red {} de {}", k + 1, redes.len()),
        }
        .into();
        cfg["nodos"] = format!("nodos{suf}.csv").into();
        es::configurar(&mut cfg, &rc, *sed, &nombre, csv.lines().next().unwrap_or_default());
        escribir(&format!("red{suf}.json"), &serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?)?;
    }
    Ok(json)
}

/// Recalcula la longitud de los tramos del nodo `i` y de sus hijos según el plano.
fn ajustar_longitudes(rd: &mut Red, i: usize) {
    let nombre = rd.nodos[i].nodo.clone();
    let afectados: Vec<usize> = (0..rd.nodos.len()).filter(|&k| k == i || rd.nodos[k].padre == nombre).collect();
    for k in afectados {
        if let Some(l) = longitud_plano(rd, k) {
            rd.nodos[k].longitud_m = (l * 100.0).round() / 100.0;
        }
    }
}

fn nombre_libre(rd: &Red) -> String {
    (1..).map(|k| format!("{k:02}")).find(|n| !rd.nodos.iter().any(|x| &x.nodo == n)).unwrap()
}

fn color_caida(pct: f64, max: f64) -> egui::Color32 {
    if pct <= 0.6 * max {
        egui::Color32::from_rgb(46, 160, 67)
    } else if pct <= max {
        egui::Color32::from_rgb(214, 162, 0)
    } else {
        egui::Color32::from_rgb(210, 40, 40)
    }
}

fn barra(app: &mut App, ui: &mut egui::Ui) {
    let st = &mut app.red;
    ui.horizontal_wrapped(|ui| {
        if ui.button("Abrir red…").on_hover_text("red.json de GridCraft o .red de REDCAD (se importa a una carpeta nueva)").clicked() {
            if let Some(r) = rfd::FileDialog::new().add_filter("Red (GridCraft .json, REDCAD .red)", &["json", "red"]).pick_file() {
                let res = st.abrir(&r);
                if let Err(e) = res {
                    app.error = Some(e);
                } else {
                    app.estado = format!("Red abierta: {}", r.display());
                }
                return;
            }
        }
        for (mt, titulo, ayuda) in [
            (false, "Nueva red…", "Red secundaria (BT): crea una carpeta con plantillas (no sobrescribe) y la abre"),
            (true, "Nueva red primaria…", "Red primaria 22,9 kV: cargas por subestación (kW en «Carga especial») y conductores AAAC de EJEMPLO"),
        ] {
            if ui.button(titulo).on_hover_text(ayuda).clicked() {
                if let Some(c) = elegir_carpeta("Carpeta de la red", None) {
                    match crear(&c, mt).and_then(|r| st.abrir(&r).map(|_| r)) {
                        Ok(r) => app.estado = format!("Red creada en {} — dibuje los postes en el plano", r.display()),
                        Err(e) => app.error = Some(e),
                    }
                    return;
                }
            }
        }
        let hay = st.red.is_some();
        if ui.add_enabled(hay && st.ruta.is_some(), egui::Button::new("Guardar")).clicked() {
            match st.guardar() {
                Ok(r) => app.estado = format!("Red guardada en {}", r.display()),
                Err(e) => app.error = Some(e),
            }
        }
        if ui.add_enabled(hay, egui::Button::new(egui::RichText::new("Calcular").strong())).clicked() {
            match st.calcular() {
                Ok(m) => app.estado = m,
                Err(e) => app.error = Some(e),
            }
        }
        if ui.add_enabled(st.resultado.is_some(), egui::Button::new("Exportar…")).clicked() {
            if let Some(c) = elegir_carpeta("Carpeta de salida (GridCraft)", st.ruta.as_deref().and_then(Path::parent)) {
                match st.exportar(&c, &app.doc.zona_utm) {
                    Ok(out) => {
                        app.estado = format!("Exportados {} archivo(s) en {}", out.len(), c.display());
                        abrir_externo(&c);
                    }
                    Err(e) => app.error = Some(e),
                }
            }
        }
        if ui.add_enabled(hay, egui::Button::new("Autodistribuir desde lotes…"))
            .on_hover_text("Ubica los postes BT para que cada lote quede al alcance de una acometida y los une a la SED (como REDCAD). Reemplaza los nodos; Ctrl+Z deshace.")
            .clicked()
        {
            let conductor = st.red.as_ref().and_then(|r| r.conductores.first().map(|c| c.formacion.clone())).unwrap_or_default();
            st.autodist = Some(red::ParamAutodistribucion { conductor, ..Default::default() });
        }
        if ui.add_enabled(hay, egui::Button::new("Autodiseñar conductores"))
            .on_hover_text("Asigna a cada tramo la formación más chica (mayor K) que cumple %ΔV, corriente y pérdidas, sin mezclar fases. Mayús+clic: parte de las formaciones actuales. Ctrl+Z deshace.")
            .clicked()
        {
            let desde_minimo = !ui.input(|i| i.modifiers.shift);
            if let Some(rd) = &st.red {
                match red::autodisenar(rd, desde_minimo) {
                    Ok(a) => {
                        st.apilar();
                        let n = a.cambios.len();
                        st.red = Some(a.red);
                        match st.calcular() {
                            Ok(m) => {
                                let extra = if a.avisos.is_empty() { String::new() } else { format!(" — {}", a.avisos.join("; ")) };
                                app.estado = format!("Autodiseño: {n} tramo(s) cambiaron. {m}{extra}");
                            }
                            Err(e) => app.error = Some(e),
                        }
                    }
                    Err(e) => app.error = Some(e),
                }
            }
        }
        if ui.add_enabled(!st.pila.is_empty(), egui::Button::new("Deshacer")).on_hover_text("Ctrl+Z").clicked() {
            st.deshacer();
        }
        if ui.add_enabled(!st.rehacer.is_empty(), egui::Button::new("Rehacer")).on_hover_text("Ctrl+Y").clicked() {
            st.rehacer();
        }
        ui.separator();
        if ui.button("Fondo DXF…").on_hover_text("Plano de lotes o calles como referencia").clicked() {
            if let Some(r) = rfd::FileDialog::new().add_filter("DXF", &["dxf"]).pick_file() {
                match suite_motor::entrada::lineas_dxf(&r) {
                    Ok(l) => {
                        app.estado = format!("Fondo: {} líneas de {}", l.len(), r.display());
                        st.fondo = l;
                    }
                    Err(e) => app.error = Some(e),
                }
            }
        }
        if ui.add_enabled(st.ruta.is_some(), egui::Button::new("Cimentaciones…")).on_hover_text("Abre cimentaciones.csv de la carpeta de la red (lo crea con valores de EJEMPLO si no existe)").clicked() {
            if let Some(r) = st.ruta.as_deref().and_then(Path::parent).map(|d| d.join(suite_motor::cimentacion::ARCHIVO)) {
                if !r.exists() {
                    if let Err(e) = std::fs::write(&r, suite_motor::cimentacion::PLANTILLA) {
                        app.error = Some(format!("{}: {e}", r.display()));
                    }
                }
                app.estado = format!("Edite {} (valores y fuente) y pulse Calcular", r.display());
                abrir_externo(&r);
            }
        }
        egui::containers::menu::MenuButton::new("Capas ▾")
            .config(egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside))
            .ui(ui, |ui| {
            let c = &mut st.capas;
            ui.checkbox(&mut c.fondo, "Fondo DXF (catastro; fondo.dxf se carga solo)");
            ui.checkbox(&mut st.ver_topo, "Topografía (curvas y puntos)");
            ui.separator();
            ui.checkbox(&mut c.color_caida, "Color de tramos por %ΔV (si no, por circuito, como REDCAD)");
            ui.checkbox(&mut c.acometidas, "Acometidas y lotes (lotes.csv)");
            ui.checkbox(&mut c.vanos, "Longitud de vanos");
            ui.checkbox(&mut c.etiquetas, "Nombres y %ΔV de postes");
            ui.separator();
            ui.checkbox(&mut st.ver_simbolos, "Simbología");
            ui.add_enabled_ui(st.ver_simbolos, |ui| {
                ui.checkbox(&mut c.retenidas, "  Retenidas");
                ui.checkbox(&mut c.pat, "  Puesta a tierra");
                ui.checkbox(&mut c.alumbrado, "  Alumbrado (pastoral y luminaria)");
                ui.checkbox(&mut c.tipos, "  Postes, SED, fin de circuito y tipo de poste");
            });
        });
    });
    ui.horizontal(|ui| {
        ui.label("Herramienta:");
        ui.selectable_value(&mut st.modo, Modo::Seleccionar, "Seleccionar / mover");
        ui.selectable_value(&mut st.modo, Modo::Agregar, "Agregar poste");
        ui.selectable_value(&mut st.modo, Modo::Eliminar, "Eliminar poste");
        ui.selectable_value(&mut st.modo, Modo::Medir, "Medir").on_hover_text("Clic en dos puntos: distancia en planta");
        ui.separator();
        ui.checkbox(&mut st.mover_con_raton, "Arrastrar mueve postes").on_hover_text("Desactívelo para desplazar la vista. Rueda = zoom.");
        if let Some(rd) = &st.red {
            ui.label("Conductor de los vanos nuevos:");
            egui::ComboBox::from_id_salt("cond_nuevo").selected_text(st.conductor_nuevo.as_str()).show_ui(ui, |ui| {
                for c in &rd.conductores {
                    ui.selectable_value(&mut st.conductor_nuevo, c.formacion.clone(), &c.formacion);
                }
            });
        }
    });
    if !st.resumen.is_empty() {
        ui.label(egui::RichText::new(if st.obsoleto { format!("{} (red modificada: pulse Calcular)", st.resumen) } else { st.resumen.clone() }).strong());
    }
}

fn plano(app: &mut App, ui: &mut egui::Ui, alto: f32) {
    let topo: Option<(Vec<Vec<[f64; 2]>>, Vec<[f64; 2]>)> = if app.red.ver_topo {
        app.doc.topografia().ok().map(|t| {
            (
                t.curvas.iter().map(|c| c.xy.clone()).collect(),
                t.puntos.iter().map(|p| [p.este, p.norte]).collect(),
            )
        })
    } else {
        None
    };
    let st = &mut app.red;
    let Some(rd) = &mut st.red else {
        ui.centered_and_justified(|ui| ui.label("Abra una red (red.json) o cree una nueva y dibuje los postes en el plano."));
        return;
    };
    let max = if rd.caida_max_pct > 0.0 { rd.caida_max_pct } else { 5.0 };
    let pct: std::collections::HashMap<String, f64> = st
        .resultado
        .as_ref()
        .filter(|_| !st.obsoleto)
        .map(|r| r.tramos.iter().map(|t| (t.nodo.clone(), t.dv_pct)).collect())
        .unwrap_or_default();
    let pos = |n: &Nodo| Some([n.este?, n.norte?]);
    let mut accion: Option<Box<dyn FnOnce(&mut EstadoRed)>> = None;
    let (modo, sel, mover) = (st.modo, st.sel, st.mover_con_raton);
    let medir_desde = st.medir_desde.filter(|_| modo == Modo::Medir);
    let multi = st.multi.clone();
    let mayus = ui.input(|i| i.modifiers.shift);
    let arrastre = st.arrastre;
    let nodos = rd.nodos.clone();
    let simbolos = st.ver_simbolos.then(|| {
        // tamaño del símbolo: 1/80 de la extensión de la red
        let xy: Vec<[f64; 2]> = nodos.iter().filter_map(pos).collect();
        let ext = |k: usize| xy.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max) - xy.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
        let u = if xy.len() > 1 { (ext(0).max(ext(1)) / 80.0).max(0.5) } else { 1.0 };
        (simbolos_red(rd, u), u)
    });
    let circ = red::circuitos(rd);
    let capas = st.capas;
    let plot = Plot::new("plano_red").legend(Legend::default()).data_aspect(1.0).height(alto).x_axis_label("Este (m)").y_axis_label("Norte (m)")
        .allow_drag(!(mover && modo == Modo::Seleccionar)).allow_double_click_reset(false);
    plot.show(ui, |pu| {
        for (k, l) in st.fondo.iter().enumerate().filter(|_| capas.fondo) {
            pu.line(Line::new(if k == 0 { "Fondo DXF" } else { "" }, PlotPoints::from(l.clone())).color(egui::Color32::from_gray(140)).width(0.6));
        }
        if let Some((curvas, puntos)) = &topo {
            for (k, c) in curvas.iter().enumerate() {
                pu.line(Line::new(if k == 0 { "Curvas de nivel" } else { "" }, PlotPoints::from(c.clone())).color(egui::Color32::from_rgb(150, 110, 60)).width(0.5));
            }
            pu.points(Points::new("", puntos.clone()).radius(1.0).color(egui::Color32::from_gray(120)));
        }
        // simbología y colores de REDCAD (capas R_*, colores ACI)
        let rgb = |aci: u8| {
            let [r, g, b] = red::aci_rgb(aci);
            egui::Color32::from_rgb(r, g, b)
        };
        let color_capa = |c: &str| rgb(red::CAPAS_REDCAD.iter().find(|x| x.0 == c).map_or(7, |x| x.1));
        let dibujar = |pu: &mut egui_plot::PlotUi, nombre: &str, t: &red::Trazo, col: egui::Color32| match t {
            red::Trazo::Linea(v) => pu.line(Line::new(nombre, PlotPoints::from(v.clone())).color(col).width(1.3)),
            red::Trazo::Circulo(c, r) => pu.line(
                Line::new(nombre, PlotPoints::from((0..=32).map(|k| k as f64 * std::f64::consts::TAU / 32.0).map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()]).collect::<Vec<_>>()))
                    .color(col)
                    .width(1.3),
            ),
            red::Trazo::Relleno(v) => pu.polygon(egui_plot::Polygon::new(nombre, PlotPoints::from(v.clone())).fill_color(col).stroke(egui::Stroke::new(1.0, col))),
        };
        // acometidas: lote → su poste (sigue al poste si se mueve)
        if let (Some((_, u)), true) = (&simbolos, capas.acometidas) {
            let rd_dib = Red { nodos: nodos.clone(), ..rd.clone() };
            let mut primera = true;
            for (c, t) in red::trazos_acometidas(&rd_dib, &st.lotes, *u) {
                dibujar(pu, if std::mem::take(&mut primera) { "Acometida" } else { "" }, &t, color_capa(c));
            }
            if capas.etiquetas {
                for (nombre, _, xy) in &st.lotes {
                    pu.text(Text::new("", PlotPoint::new(xy[0], xy[1]), egui::RichText::new(nombre).small()).anchor(egui::Align2::LEFT_TOP).color(color_capa("R_ACOMETIDA")));
                }
            }
        }
        // tramos: color del circuito (REDCAD) o de la caída de tensión
        let mut vistos = std::collections::HashSet::new();
        for n in &nodos {
            let (Some(a), Some(p)) = (pos(n), nodos.iter().find(|x| x.nodo == n.padre).and_then(pos)) else { continue };
            let (color, nombre) = if capas.color_caida {
                (pct.get(&n.nodo).map_or(egui::Color32::from_rgb(70, 130, 220), |&x| color_caida(x, max)), String::new())
            } else {
                let k = circ.get(&n.nodo).copied().unwrap_or(0);
                (rgb(red::COLORES_CIRCUITO[k % 4]), if vistos.insert(k) { format!("Circuito {}", k + 1) } else { String::new() })
            };
            pu.line(Line::new(nombre, PlotPoints::from(vec![p, a])).color(color).width(2.5));
            if capas.vanos {
                pu.text(Text::new("", PlotPoint::new((a[0] + p[0]) / 2.0, (a[1] + p[1]) / 2.0),
                    egui::RichText::new(format!("{:.0} m", n.longitud_m)).small()).color(egui::Color32::from_gray(170)));
            }
        }
        // simbología (solo dibujo)
        if let Some((s, u)) = &simbolos {
            let visible = |c: &str| match c {
                "R_RETENIDA_RS" => capas.retenidas,
                "R_PASTORAL" => capas.alumbrado,
                "R_PTIERRA" => capas.pat,
                _ => capas.tipos,
            };
            let leyenda = |c: &str| match c {
                "R_POSTE_S" => "Poste",
                "R_SUBEST" => "SED",
                "R_RETENIDA_RS" => "Retenida",
                "R_PTIERRA" => "Puesta a tierra",
                "R_PASTORAL" => "Pastoral y luminaria",
                "R_FIN_CIRCUITO" => "Fin de circuito",
                _ => "",
            };
            let mut ya = std::collections::HashSet::new();
            for (c, t) in red::trazos_redcad(s, *u).iter().filter(|(c, _)| visible(c)) {
                dibujar(pu, if ya.insert(*c) { leyenda(c) } else { "" }, t, color_capa(c));
            }
            for (p, (_, nl)) in s.pastorales.iter().zip(&s.luminarias).filter(|_| capas.alumbrado) {
                if *nl > 1.0 {
                    pu.text(Text::new("", PlotPoint::new(p[1][0], p[1][1]), egui::RichText::new(format!("{nl:.0}L")).small()).anchor(egui::Align2::LEFT_CENTER).color(color_capa("R_PASTORAL")));
                }
            }
            for (p, t) in s.tipos.iter().filter(|_| capas.tipos) {
                pu.text(Text::new("", PlotPoint::new(p[0], p[1]), egui::RichText::new(t).small()).anchor(egui::Align2::LEFT_TOP).color(egui::Color32::from_gray(150)));
            }
        }
        // postes: el símbolo es el de REDCAD; el punto solo marca la selección (y los postes sin simbología)
        for (i, n) in nodos.iter().enumerate() {
            let Some(a) = pos(n) else { continue };
            let raiz = n.padre.is_empty();
            let elegido = sel == Some(i) || multi.contains(&i);
            let c = if elegido { egui::Color32::from_rgb(230, 126, 34) } else if raiz { rgb(80) } else { egui::Color32::WHITE };
            if elegido || simbolos.is_none() || !capas.tipos {
                pu.points(Points::new("", vec![a]).radius(if raiz { 7.0 } else { 4.5 }).color(c).filled(true));
            }
            let etiqueta = match pct.get(&n.nodo) {
                Some(x) => format!("{} ({x:.1} %)", n.nodo),
                None => n.nodo.clone(),
            };
            if capas.etiquetas || sel == Some(i) {
                pu.text(Text::new("", PlotPoint::new(a[0], a[1]), egui::RichText::new(etiqueta).small()).anchor(egui::Align2::LEFT_BOTTOM).color(c));
            }
        }
        // medición en curso: línea elástica hasta el puntero
        if let (Some(a), Some(x)) = (medir_desde, pu.pointer_coordinate()) {
            pu.line(Line::new("", PlotPoints::from(vec![a, [x.x, x.y]])).color(egui::Color32::from_rgb(255, 120, 200)).width(1.5));
        }
        // interacción
        let resp = pu.response().clone();
        let puntero = pu.pointer_coordinate();
        let cerca = |x: Option<PlotPoint>| -> Option<usize> {
            let x = x?;
            let px = pu.transform().position_from_point(&x);
            nodos
                .iter()
                .enumerate()
                .filter_map(|(i, n)| Some((i, pu.transform().position_from_point(&PlotPoint::new(n.este?, n.norte?)).distance(px))))
                .filter(|(_, d)| *d < 12.0)
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
                .map(|(i, _)| i)
        };
        match modo {
            Modo::Seleccionar => {
                if resp.clicked() {
                    let i = cerca(puntero);
                    accion = Some(Box::new(move |st: &mut EstadoRed| {
                        if mayus {
                            // Mayús+clic: agrega o quita el poste de la selección múltiple
                            let Some(i) = i else { return };
                            if st.multi.is_empty() {
                                st.multi.extend(st.sel);
                            }
                            match st.multi.binary_search(&i) {
                                Ok(k) => {
                                    st.multi.remove(k);
                                }
                                Err(k) => st.multi.insert(k, i),
                            }
                            st.sel = st.multi.last().copied();
                        } else {
                            st.multi.clear();
                            st.sel = i;
                        }
                    }));
                }
                if mover && resp.drag_started() {
                    if let Some(i) = cerca(puntero) {
                        accion = Some(Box::new(move |st: &mut EstadoRed| {
                            st.apilar();
                            st.arrastre = Some(i);
                            st.sel = Some(i);
                        }));
                    }
                }
                if let (Some(i), Some(x), true) = (arrastre, puntero, resp.dragged()) {
                    accion = Some(Box::new(move |st: &mut EstadoRed| {
                        if let Some(rd) = &mut st.red {
                            rd.nodos[i].este = Some(x.x);
                            rd.nodos[i].norte = Some(x.y);
                            ajustar_longitudes(rd, i);
                        }
                    }));
                }
                if resp.drag_stopped() {
                    accion = Some(Box::new(|st: &mut EstadoRed| st.arrastre = None));
                }
            }
            Modo::Agregar => {
                if resp.clicked() {
                    if let Some(x) = puntero {
                        accion = Some(Box::new(move |st: &mut EstadoRed| {
                            st.apilar();
                            let cond = st.conductor_nuevo.clone();
                            let Some(rd) = &mut st.red else { return };
                            let raiz_existe = rd.nodos.iter().any(|n| n.padre.is_empty());
                            let padre = match st.sel.filter(|&i| i < rd.nodos.len()) {
                                Some(i) => rd.nodos[i].nodo.clone(),
                                None if raiz_existe => rd.nodos.iter().find(|n| n.padre.is_empty()).unwrap().nodo.clone(),
                                None => String::new(),
                            };
                            let nombre = if padre.is_empty() { "SED".to_string() } else { nombre_libre(rd) };
                            rd.nodos.push(Nodo {
                                nodo: nombre,
                                conductor: if padre.is_empty() { String::new() } else { cond },
                                padre,
                                este: Some(x.x),
                                norte: Some(x.y),
                                ..Default::default()
                            });
                            let i = rd.nodos.len() - 1;
                            ajustar_longitudes(rd, i);
                            st.sel = Some(i);
                        }));
                    }
                }
            }
            Modo::Medir => {
                // el segundo clic da la distancia (la línea elástica se dibuja antes)
                if resp.clicked() {
                    if let Some(x) = puntero {
                        // se engancha al poste más cercano si el clic cae sobre uno
                        let q = cerca(puntero).and_then(|i| pos(&nodos[i])).unwrap_or([x.x, x.y]);
                        accion = Some(Box::new(move |st: &mut EstadoRed| match st.medir_desde.take() {
                            None => {
                                st.medir_desde = Some(q);
                                st.resumen = "Medir: haga clic en el segundo punto".into();
                            }
                            Some(a) => {
                                let (de, dn) = (q[0] - a[0], q[1] - a[1]);
                                st.resumen = format!("Distancia {:.2} m (ΔE {de:.2} m, ΔN {dn:.2} m)", de.hypot(dn));
                            }
                        }));
                    }
                }
            }
            Modo::Eliminar => {
                if resp.clicked() {
                    if let Some(i) = cerca(puntero) {
                        accion = Some(Box::new(move |st: &mut EstadoRed| {
                            let Some(rd) = &st.red else { return };
                            let nombre = rd.nodos[i].nodo.clone();
                            if rd.nodos.iter().any(|n| n.padre == nombre) {
                                st.resumen = format!("{nombre} tiene derivaciones: elimine primero los postes que cuelgan de él");
                                return;
                            }
                            st.apilar();
                            if let Some(rd) = &mut st.red {
                                rd.nodos.remove(i);
                            }
                            st.sel = None;
                            st.multi.clear();
                        }));
                    }
                }
            }
        }
    });
    if let Some(f) = accion {
        f(st);
    }
}

fn propiedades(app: &mut App, ui: &mut egui::Ui) {
    let st = &mut app.red;
    let Some(rd) = &mut st.red else { return };
    let mut cambio = false;
    egui::ScrollArea::vertical().id_salt("prop_red").show(ui, |ui| {
        if st.multi.len() > 1 {
            ui.heading(format!("{} postes seleccionados", st.multi.len()));
            ui.label(egui::RichText::new(st.multi.iter().filter_map(|&i| rd.nodos.get(i)).map(|n| n.nodo.as_str()).collect::<Vec<_>>().join(", ")).small());
            ui.label("Marque los datos que se copian a todos; los demás no cambian (un campo vacío lo borra).");
            if ui.button("Copiar del primero").on_hover_text("Toma la estructura del primer poste de la selección como modelo").clicked() {
                if let Some(n) = st.multi.first().and_then(|&i| rd.nodos.get(i)) {
                    st.modelo = n.estructura.clone();
                }
            }
            let e = &mut st.modelo;
            egui::Grid::new("estr_multi").num_columns(3).show(ui, |ui| {
                for (k, c) in CampoEstructura::TODOS.into_iter().enumerate() {
                    ui.checkbox(&mut st.campos[k], c.nombre());
                    match c {
                        CampoEstructura::Armado => ui.add(egui::TextEdit::singleline(&mut e.armado).desired_width(110.0)),
                        CampoEstructura::Soporte => ui.add(egui::TextEdit::singleline(&mut e.soporte).desired_width(110.0)),
                        CampoEstructura::Pat => ui.add(egui::TextEdit::singleline(&mut e.pat).desired_width(110.0)),
                        CampoEstructura::Caja => ui.add(egui::TextEdit::singleline(&mut e.caja).desired_width(110.0)),
                        CampoEstructura::Pastoral => ui.add(egui::TextEdit::singleline(&mut e.pastoral).desired_width(110.0)),
                        CampoEstructura::Retenida => ui.add(egui::TextEdit::singleline(&mut e.retenida).desired_width(110.0)),
                        CampoEstructura::Conectores => ui.label(format!("{} tipo(s), del modelo", e.conectores.len())),
                        CampoEstructura::Acometidas => {
                            let mut a = e.acometidas.join(";");
                            let r = ui.add(egui::TextEdit::singleline(&mut a).desired_width(110.0)).on_hover_text("C corta, L larga, X extra larga; 3 trifásica; M con murete. Ej.: C;C;L3");
                            if r.changed() {
                                e.acometidas = a.split(';').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
                            }
                            r
                        }
                    };
                    match c {
                        CampoEstructura::Soporte => {
                            ui.add(egui::DragValue::new(&mut e.n_soportes).speed(1.0).range(0.0..=9.0).prefix("× "));
                        }
                        CampoEstructura::Retenida => {
                            ui.add(egui::DragValue::new(&mut e.n_retenidas).speed(1.0).range(0.0..=9.0).prefix("× "));
                        }
                        _ => {
                            ui.label("");
                        }
                    }
                    ui.end_row();
                }
            });
            let campos: Vec<CampoEstructura> = CampoEstructura::TODOS.into_iter().zip(st.campos).filter(|x| x.1).map(|x| x.0).collect();
            if ui.add_enabled(!campos.is_empty(), egui::Button::new(format!("Aplicar a {} postes", st.multi.len()))).clicked() {
                let copia = rd.nodos.clone();
                let n = asignar_estructura(rd, &st.multi, &st.modelo, &campos);
                if n > 0 {
                    st.pila.push(copia);
                    if st.pila.len() > 100 {
                        st.pila.remove(0);
                    }
                    st.rehacer.clear();
                    cambio = true;
                }
                st.resumen = format!("Estructura asignada: {n} poste(s) cambiaron");
            }
            if ui.button("Quitar selección").clicked() {
                st.multi.clear();
            }
            ui.separator();
        } else if let Some(i) = st.sel.filter(|&i| i < rd.nodos.len()) {
            ui.heading("Poste / nodo");
            let otros: Vec<String> = rd.nodos.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, n)| n.nodo.clone()).collect();
            let formaciones: Vec<String> = rd.conductores.iter().map(|c| c.formacion.clone()).collect();
            let viejo = rd.nodos[i].nodo.clone();
            let mut renombrar = None;
            {
                let n = &mut rd.nodos[i];
                egui::Grid::new("nodo").num_columns(2).show(ui, |ui| {
                    ui.label("Nombre");
                    let mut nombre = n.nodo.clone();
                    if ui.text_edit_singleline(&mut nombre).lost_focus() && nombre.trim() != viejo && !nombre.trim().is_empty() {
                        renombrar = Some(nombre.trim().to_string());
                    }
                    ui.end_row();
                    if !n.padre.is_empty() {
                        ui.label("Padre");
                        egui::ComboBox::from_id_salt("padre").selected_text(n.padre.as_str()).show_ui(ui, |ui| {
                            for o in &otros {
                                cambio |= ui.selectable_value(&mut n.padre, o.clone(), o).changed();
                            }
                        });
                        ui.end_row();
                        ui.label("Conductor");
                        egui::ComboBox::from_id_salt("cond").selected_text(n.conductor.as_str()).show_ui(ui, |ui| {
                            for f in &formaciones {
                                cambio |= ui.selectable_value(&mut n.conductor, f.clone(), f).changed();
                            }
                        });
                        ui.end_row();
                        cambio |= num(ui, "Longitud del vano", &mut n.longitud_m, 0.5, " m");
                    }
                    cambio |= num(ui, "Lotes (SP)", &mut n.lotes, 1.0, "");
                    cambio |= num(ui, "Carga especial", &mut n.kw_ce, 0.1, " kW");
                    cambio |= num(ui, "Lámparas (AP)", &mut n.lamparas, 1.0, "");
                    let mut e = n.este.unwrap_or(0.0);
                    let mut no = n.norte.unwrap_or(0.0);
                    if num(ui, "Este", &mut e, 0.5, " m") {
                        n.este = Some(e);
                        cambio = true;
                    }
                    if num(ui, "Norte", &mut no, 0.5, " m") {
                        n.norte = Some(no);
                        cambio = true;
                    }
                });
                ui.separator();
                ui.label(egui::RichText::new("Estructura (metrado)").strong());
                let e = &mut n.estructura;
                egui::Grid::new("estr").num_columns(2).show(ui, |ui| {
                    for (t, v) in [("Armado", &mut e.armado), ("Soporte", &mut e.soporte), ("Puesta a tierra", &mut e.pat), ("Caja derivación", &mut e.caja),
                        ("Pastoral", &mut e.pastoral), ("Retenida", &mut e.retenida)]
                    {
                        ui.label(t);
                        cambio |= ui.add(egui::TextEdit::singleline(v).desired_width(120.0)).changed();
                        ui.end_row();
                    }
                    cambio |= num(ui, "N.° de retenidas", &mut e.n_retenidas, 1.0, "");
                    ui.label("Acometidas").on_hover_text("C corta, L larga, X extra larga; 3 trifásica; M con murete. Ej.: C;C;L3");
                    let mut a = e.acometidas.join(";");
                    if ui.add(egui::TextEdit::singleline(&mut a).desired_width(120.0)).changed() {
                        e.acometidas = a.split(';').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
                        cambio = true;
                    }
                    ui.end_row();
                });
            }
            if let Some(nuevo) = renombrar {
                if rd.nodos.iter().any(|n| n.nodo == nuevo) {
                    st.resumen = format!("Ya existe un nodo {nuevo}");
                } else {
                    for n in &mut rd.nodos {
                        if n.padre == viejo {
                            n.padre = nuevo.clone();
                        }
                    }
                    rd.nodos[i].nodo = nuevo;
                    cambio = true;
                }
            }
            if !rd.nodos[i].padre.is_empty() && ui.button("Longitud según el plano").clicked() {
                if let Some(l) = longitud_plano(rd, i) {
                    rd.nodos[i].longitud_m = (l * 100.0).round() / 100.0;
                    cambio = true;
                }
            }
            ui.separator();
        } else {
            ui.label("Seleccione un poste en el plano para ver y editar sus datos. Mayús+clic agrega postes a la selección para asignarles la misma estructura.");
            ui.separator();
        }
        egui::CollapsingHeader::new("Parámetros de la red").default_open(st.sel.is_none()).show(ui, |ui| {
            egui::Grid::new("par_red").num_columns(2).show(ui, |ui| {
                ui.label("Nombre");
                cambio |= ui.text_edit_singleline(&mut rd.nombre).changed();
                ui.end_row();
                ui.label("Sistema");
                egui::ComboBox::from_id_salt("sist").selected_text(rd.sistema.as_str()).show_ui(ui, |ui| {
                    for s in ["3F", "1F"] {
                        cambio |= ui.selectable_value(&mut rd.sistema, s.to_string(), s).changed();
                    }
                });
                ui.end_row();
                cambio |= num(ui, "Tensión (fase-fase)", &mut rd.tension_v, 1.0, " V");
                let mut vfn = rd.tension_fn_v.unwrap_or(0.0);
                if num(ui, "Tensión fase-neutro (0 = auto)", &mut vfn, 1.0, " V") {
                    rd.tension_fn_v = (vfn > 0.0).then_some(vfn);
                    cambio = true;
                }
                cambio |= num(ui, "Calificación por lote", &mut rd.calificacion_kw_lote, 0.01, " kW");
                cambio |= num(ui, "F. simultaneidad SP", &mut rd.fs_sp, 0.01, "");
                cambio |= num(ui, "Factor de potencia SP", &mut rd.fp_sp, 0.01, "");
                cambio |= num(ui, "F. simultaneidad CE", &mut rd.fs_ce, 0.01, "");
                cambio |= num(ui, "Potencia por lámpara", &mut rd.kw_lampara, 0.005, " kW");
                cambio |= num(ui, "Factor de potencia AP", &mut rd.fp_ap, 0.01, "");
                cambio |= num(ui, "Caída máxima", &mut rd.caida_max_pct, 0.1, " %");
                cambio |= num(ui, "Pérdidas máximas", &mut rd.perdidas_max_pct, 0.1, " %");
                cambio |= num(ui, "Factor de carga", &mut rd.factor_carga, 0.01, "");
                cambio |= num(ui, "Transformador", &mut rd.transformador_kva, 1.0, " kVA");
            });
        });
        egui::CollapsingHeader::new("Conductores").show(ui, |ui| {
            egui::Grid::new("conds").striped(true).num_columns(5).show(ui, |ui| {
                for t in ["Formación", "K (Ω/km)", "R (Ω/km)", "Fases", "I máx. (A)"] {
                    ui.label(egui::RichText::new(t).small().strong());
                }
                ui.end_row();
                for c in rd.conductores.iter_mut() {
                    ui.label(&c.formacion);
                    for v in [&mut c.k_ohm_km, &mut c.r_ohm_km, &mut c.fases, &mut c.corriente_max_a] {
                        let mut x = v.unwrap_or(0.0);
                        if ui.add(egui::DragValue::new(&mut x).speed(0.01)).changed() {
                            *v = Some(x);
                            cambio = true;
                        }
                    }
                    ui.end_row();
                }
            });
            if ui.button("Agregar formación").clicked() {
                rd.conductores.push(ConductorRed { formacion: format!("F{}", rd.conductores.len() + 1), ..Default::default() });
                cambio = true;
            }
        });
    });
    if cambio {
        st.obsoleto = true;
        st.modificado = true;
    }
}

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    ventana_autodistribucion(app, &ui.ctx().clone());
    egui::Panel::top("red_barra").show(ui, |ui| barra(app, ui));
    egui::Panel::right("red_prop").resizable(true).default_size(330.0).show(ui, |ui| propiedades(app, ui));
    egui::CentralPanel::default().show(ui, |ui| {
        let hay_tablas = !app.red.tablas.is_empty();
        let alto = if hay_tablas { (ui.available_height() * 0.62).max(260.0) } else { ui.available_height() };
        plano(app, ui, alto);
        // Supr: elimina el poste seleccionado (si no tiene derivaciones)
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) && !ui.ctx().egui_wants_keyboard_input() {
            let st = &mut app.red;
            if let (Some(i), Some(rd)) = (st.sel, &st.red) {
                let nombre = rd.nodos[i].nodo.clone();
                if rd.nodos.iter().any(|n| n.padre == nombre) {
                    st.resumen = format!("{nombre} tiene derivaciones: elimine primero los postes que cuelgan de él");
                } else {
                    st.apilar();
                    if let Some(rd) = &mut st.red {
                        rd.nodos.remove(i);
                    }
                    st.sel = None;
                    st.multi.clear();
                }
            }
        }
        if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) {
            app.red.deshacer();
        }
        if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) && !ui.ctx().egui_wants_keyboard_input() {
            app.red.rehacer();
        }
        let st = &mut app.red;
        if hay_tablas {
            ui.horizontal_wrapped(|ui| {
                for (k, t) in st.tablas.iter().enumerate() {
                    ui.selectable_value(&mut st.hoja, k, &t.nombre);
                }
            });
            ui.separator();
            let t = st.tablas[st.hoja].clone();
            ver_tabla(ui, &t, &format!("red_{}", t.nombre));
        }
    });
}

/// Capas del plano de GridCraft (además de topografía y simbología).
#[derive(Clone, Copy)]
struct Capas {
    fondo: bool,
    color_caida: bool,
    pat: bool,
    acometidas: bool,
    vanos: bool,
    etiquetas: bool,
    retenidas: bool,
    alumbrado: bool,
    tipos: bool,
}

impl Default for Capas {
    fn default() -> Self {
        Capas { fondo: true, color_caida: false, pat: true, acometidas: true, vanos: true, etiquetas: true, retenidas: true, alumbrado: true, tipos: true }
    }
}

/// Ventana de la autodistribución BT desde lotes: parámetros y origen de los lotes.
fn ventana_autodistribucion(app: &mut App, ctx: &egui::Context) {
    let Some(mut par) = app.red.autodist.clone() else { return };
    let mut abierto = true;
    let mut desde: Option<bool> = None; // Some(true) catastro del proyecto, Some(false) DXF
    let formaciones: Vec<String> = app.red.red.as_ref().map(|r| r.conductores.iter().map(|c| c.formacion.clone()).collect()).unwrap_or_default();
    let n_catastro = app.doc.catastro.len();
    egui::Window::new("Autodistribuir red BT desde lotes").open(&mut abierto).default_width(460.0).show(ctx, |ui| {
        ui.label(egui::RichText::new(
            "Cada lote queda a no más de la acometida larga de un poste; los postes se unen a la SED por el árbol de menor \
             longitud y los vanos largos se parten. La SED es el poste seleccionado o el centro de los lotes. No sigue calles: \
             revise y mueva los postes después. Reemplaza los nodos de la red (Ctrl+Z deshace).",
        ).small());
        egui::Grid::new("autodist").num_columns(2).show(ui, |ui| {
            num(ui, "Vano máximo", &mut par.vano_max_m, 1.0, " m");
            num(ui, "Acometida corta hasta", &mut par.acometida_corta_m, 1.0, " m");
            num(ui, "Acometida larga hasta", &mut par.acometida_larga_m, 1.0, " m");
            ui.label("Conductor");
            egui::ComboBox::from_id_salt("autodist_cond").selected_text(par.conductor.as_str()).show_ui(ui, |ui| {
                for f in &formaciones {
                    ui.selectable_value(&mut par.conductor, f.clone(), f);
                }
            });
            ui.end_row();
        });
        ui.label(egui::RichText::new("Acometidas 15 m / 30 m: longitud de conductor de las láminas 007 y 008 de la DGE RD 023-2003; el vano máximo es dato del proyecto.").small());
        ui.horizontal(|ui| {
            if ui.add_enabled(n_catastro > 0, egui::Button::new(format!("Desde el catastro del proyecto ({n_catastro} predios)"))).clicked() {
                desde = Some(true);
            }
            if ui.button("Desde un DXF de lotes…").on_hover_text("Polilíneas cerradas (centro de cada una) o puntos").clicked() {
                desde = Some(false);
            }
        });
    });
    app.red.autodist = if abierto { Some(par.clone()) } else { None };
    let Some(cat) = desde else { return };
    let lotes: Result<Vec<[f64; 2]>, String> = if cat {
        Ok(app.doc.catastro.iter().map(|p| {
            let n = p.xy.len() as f64;
            p.xy.iter().fold([0.0, 0.0], |a, q| [a[0] + q[0] / n, a[1] + q[1] / n])
        }).collect())
    } else {
        match rfd::FileDialog::new().add_filter("DXF de lotes", &["dxf"]).pick_file() {
            None => return,
            Some(r) => suite_motor::entrada::predios_dxf(&r)
                .map(|ps| ps.iter().map(|p| {
                    let n = p.xy.len() as f64;
                    p.xy.iter().fold([0.0, 0.0], |a, q| [a[0] + q[0] / n, a[1] + q[1] / n])
                }).collect())
                .or_else(|_| suite_motor::entrada::leer_puntos_dxf(&r, None).map(|v| v.iter().map(|q| [q[0], q[1]]).collect())),
        }
    };
    let st = &mut app.red;
    let r = lotes.and_then(|lotes| {
        let sed = st
            .sel
            .and_then(|i| st.red.as_ref().and_then(|rd| rd.nodos.get(i)).and_then(|n| Some([n.este?, n.norte?])))
            .unwrap_or_else(|| {
                let n = lotes.len().max(1) as f64;
                lotes.iter().fold([0.0, 0.0], |a, q| [a[0] + q[0] / n, a[1] + q[1] / n])
            });
        let nodos = red::autodistribuir(&lotes, sed, &par)?;
        st.apilar();
        let (n, l) = (nodos.len(), lotes.len());
        if let Some(rd) = &mut st.red {
            rd.nodos = nodos;
        }
        st.sel = None;
        st.autodist = None;
        let m = st.calcular()?;
        Ok(format!("Red autodistribuida: {} postes para {l} lotes. {m}", n - 1))
    });
    match r {
        Ok(m) => app.estado = m,
        Err(e) => app.error = Some(e),
    }
}
