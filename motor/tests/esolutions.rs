//! Lector de `.red` de REDCAD con archivos sintéticos (RC0300 sin etiquetas y RC0303 con etiquetas)
//! y, si están instalados, con los ejemplos de REDCAD en `C:\esolutions`.

use suite_motor::esolutions::{leer_redcad, nodos_csv};

/// Archivo mínimo: cabecera, relleno, tabla de nodos y tabla de tramos.
fn sintetico(version: &[u8; 6], nodos: &[(i32, &str, f64, f64)], tramos: &[(i32, i32, i32)]) -> Vec<u8> {
    let mut b = version.to_vec();
    b.extend([0x2c, 1, 0, 0, 0xfa, 0, 0, 0]); // basura de cabecera que no debe confundir al lector
    b.extend((nodos.len() as i32).to_le_bytes());
    for (id, etq, e, n) in nodos {
        b.extend(id.to_le_bytes());
        b.push(etq.len() as u8);
        b.extend(etq.as_bytes());
        let mut cola = vec![0u8; 116];
        cola[..4].copy_from_slice(&0x12i32.to_le_bytes());
        cola[4] = b'M';
        cola[5..13].copy_from_slice(&e.to_le_bytes());
        cola[13..21].copy_from_slice(&n.to_le_bytes());
        b.extend(cola);
    }
    b.extend((tramos.len() as i32).to_le_bytes());
    let pos = |id: i32| nodos.iter().find(|x| x.0 == id).map(|x| (x.2, x.3)).unwrap();
    for (id, a, c) in tramos {
        let (p, q) = (pos(*a), pos(*c));
        let mut r = vec![0u8; 43];
        r[..4].copy_from_slice(&id.to_le_bytes());
        r[4..8].copy_from_slice(&a.to_le_bytes());
        r[8..12].copy_from_slice(&c.to_le_bytes());
        r[12..20].copy_from_slice(&((q.0 - p.0).hypot(q.1 - p.1)).to_le_bytes());
        r[28] = 1;
        b.extend(r);
    }
    b.extend([0u8; 64]);
    b
}

#[test]
fn rc0300_sin_etiquetas() {
    let b = sintetico(b"RC0300", &[(1, "", 767390.0, 8453746.0), (2, "", 767390.0, 8453846.0), (4, "", 767490.0, 8453846.0)],
        &[(1, 1, 2), (2, 2, 4)]);
    let (n, t) = leer_redcad(&b).unwrap();
    assert_eq!(n.len(), 3);
    assert_eq!(n[2].id, 4); // ids no correlativos (nodo borrado)
    assert_eq!((t[1].desde, t[1].hasta), (2, 4));
    assert!((t[0].longitud_m - 100.0).abs() < 1e-9);
    let csv = nodos_csv(&n, &t, "3x35+16/25").unwrap();
    assert!(csv.contains("\n1,,,,0,0,0,767390.000,8453746.000\n"), "{csv}");
    assert!(csv.contains("\n4,2,100.00,3x35+16/25,0,0,0,"), "{csv}");
}

#[test]
fn rc0303_con_etiquetas() {
    let b = sintetico(b"RC0303", &[(14, "SED", 0.0, 0.0), (15, "P1", 80.0, 0.0), (16, "P1", 80.0, 30.0)],
        &[(23, 14, 15), (24, 15, 16)]);
    let (n, t) = leer_redcad(&b).unwrap();
    assert_eq!(n[0].etiqueta, "SED");
    let csv = nodos_csv(&n, &t, "C").unwrap();
    // "P1" repetida -> se usa el número
    assert!(csv.contains("\nSED,,,"), "{csv}");
    assert!(csv.contains("\n15,SED,80.00,C,"), "{csv}");
    assert!(csv.contains("\n16,15,30.00,C,"), "{csv}");
}

#[test]
fn rechaza_lo_que_no_es_redcad() {
    assert!(leer_redcad(b"{\"nombre\": \"red\"}").is_err());
    assert!(leer_redcad(b"RC0300 sin tablas").is_err());
}

#[test]
fn ejemplos_instalados_de_redcad() {
    let raiz = std::path::Path::new(r"C:\esolutions");
    if !raiz.exists() {
        return; // sin REDCAD instalado en esta PC
    }
    let mut pila = vec![raiz.to_path_buf()];
    let mut vistos = 0;
    while let Some(d) = pila.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                pila.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("red")) {
                let (n, t) = leer_redcad(&std::fs::read(&p).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                assert_eq!(t.len() + 1, n.len(), "{}", p.display());
                // casi todas las longitudes coinciden con las coordenadas (algunas se ingresan a mano)
                let xy = |id| n.iter().find(|x| x.id == id).map(|x| (x.este, x.norte)).unwrap();
                let ok = t.iter().filter(|s| { let (a, b) = (xy(s.desde), xy(s.hasta)); ((b.0 - a.0).hypot(b.1 - a.1) - s.longitud_m).abs() < 0.01 }).count();
                assert!(ok * 100 >= t.len() * 95, "{}: {ok}/{}", p.display(), t.len());
                nodos_csv(&n, &t, "C").unwrap();
                vistos += 1;
            }
        }
    }
    assert!(vistos > 0);
}
