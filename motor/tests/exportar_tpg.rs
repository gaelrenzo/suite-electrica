use suite_motor::geo::{Perfil, ESTACION, VERTICE};

#[test]
fn tpg_ida_y_vuelta() {
    // eje en L: 100 m al norte, giro 90° a la derecha, 50 m al este; más un micro-punto a 5 mm
    let pts = [(0.0, 0.0, 0.0, VERTICE), (0.005, 0.0, 0.005, ESTACION), (50.0, 0.0, 50.0, ESTACION), (100.0, 0.0, 100.0, VERTICE), (150.0, 50.0, 100.0, VERTICE)];
    let p = Perfil {
        progresiva: pts.iter().map(|x| x.0).collect(),
        este: pts.iter().map(|x| x.1).collect(),
        norte: pts.iter().map(|x| x.2).collect(),
        cota: vec![3850.0, 3850.0, 3851.5, 3852.0, 3849.0],
        tipo: pts.iter().map(|x| x.3).collect(),
    };
    let ruta = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("l.tpg");
    suite_motor::kml::escribir_tpg(&ruta, &p).unwrap();
    let b = std::fs::read(&ruta).unwrap();
    assert!(b.windows(2).any(|w| w == b"\r\n") && !b.windows(2).any(|w| w == b"\r\r"));
    assert!(b.contains(&0xB0), "° en latin-1");
    let (q, eje) = suite_motor::entrada::leer_perfil_tabular(&ruta).unwrap();
    assert_eq!(q.progresiva, vec![0.0, 50.0, 100.0, 150.0], "sin el micro-punto");
    assert_eq!(eje.len(), 3);
    // giro a la derecha: deflexión −90 (+ = izquierda) → el lector reconstruye la L
    let [x, y] = eje[2];
    assert!((x - 50.0).abs() < 1e-6 && (y - 100.0).abs() < 1e-6, "{eje:?}");
}

#[test]
fn perfil_importado_tiene_cota_en_los_extremos() {
    // RLT real (final de una línea): el fin quedaba sobre el borde del TIN y salía sin cota
    let ruta = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/archivos/perfil_fin_borde.xls");
    let mut doc = suite_motor::documento::Documento::nuevo();
    doc.importar_perfil(&ruta, None).unwrap();
    let pf = doc.topografia().unwrap().perfil.clone().unwrap();
    assert!(pf.cota.iter().all(|z| z.is_finite()), "perfil sin NaN, extremos incluidos");
}
