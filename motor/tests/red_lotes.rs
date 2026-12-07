//! `lotes.csv` junto al `red.json`: coordenadas de los lotes para dibujar las acometidas.

use suite_motor::red::leer_lotes;

#[test]
fn lee_lotes_y_tolera_que_no_exista() {
    let dir = std::env::temp_dir().join(format!("suite_lotes_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let red = dir.join("red.json");
    assert!(leer_lotes(&red).unwrap().is_empty(), "sin lotes.csv no hay lotes");
    std::fs::write(dir.join("lotes.csv"), "lote,nodo,este,norte\nC1,1-01,412705.84,8270930.59\n,1-02,\"412712,4\",8270935\n").unwrap();
    let l = leer_lotes(&red).unwrap();
    assert_eq!(l.len(), 2);
    assert_eq!(l[0], ("C1".into(), "1-01".into(), [412705.84, 8270930.59]));
    assert_eq!((l[1].0.as_str(), l[1].2[0]), ("L2", 412712.4), "sin nombre: L<n>; coma decimal");
    std::fs::write(dir.join("lotes.csv"), "lote,nodo,este,norte\nC1,1-01,,1\n").unwrap();
    assert!(leer_lotes(&red).is_err(), "fila sin coordenadas: error");
    std::fs::remove_dir_all(&dir).unwrap();
}
