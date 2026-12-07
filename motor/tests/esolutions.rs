//! Lector de `.red` de REDCAD con archivos sintéticos (RC0300 sin etiquetas y RC0303 con etiquetas,
//! catálogo, cargas y dos subestaciones) y, si están instalados, con los ejemplos en `C:\esolutions`.

use suite_motor::esolutions::{conductores_csv, leer_redcad, nodos_csv, redes_bt};

type Tramo = (i32, i32, i32, i32, u8); // id, desde, hasta, conductor, red

fn cadena(b: &mut Vec<u8>, s: &str) {
    b.push(s.len() as u8);
    b.extend(s.as_bytes());
}

/// Archivo mínimo: cabecera con catálogo `(nombre, r, k, k_ap, fases)`, nodos, tramos y, si hay
/// suministros `(nodo, kW, nombre)`, las listas de suministros, retenidas y luminarias.
fn sintetico(version: &[u8; 6], catalogo: &[(&str, f64, f64, f64, i32)], nodos: &[(i32, &str, f64, f64)],
             tramos: &[Tramo], suministros: &[(i32, f64, &str)], luminarias: &[i32]) -> Vec<u8> {
    let mut b = version.to_vec();
    b.extend([0x2c, 1, 0, 0, 0xfa, 0, 0, 0]); // basura de cabecera que no debe confundir al lector
    if !catalogo.is_empty() {
        b.extend((catalogo.len() as i32).to_le_bytes());
        for (nombre, r, k, k_ap, fases) in catalogo {
            cadena(&mut b, nombre);
            cadena(&mut b, "a");
            b.extend(0i32.to_le_bytes());
            for v in [r, r, k, k_ap] {
                b.extend(v.to_le_bytes());
            }
            b.extend(fases.to_le_bytes());
            b.extend([0u8; 28]);
            cadena(&mut b, &format!("Conductor {nombre}"));
        }
    }
    b.extend((nodos.len() as i32).to_le_bytes());
    for (id, etq, e, n) in nodos {
        b.extend(id.to_le_bytes());
        cadena(&mut b, etq);
        let mut cola = vec![0u8; 116];
        cola[..4].copy_from_slice(&0x12i32.to_le_bytes());
        cola[4] = b'M';
        cola[5..13].copy_from_slice(&e.to_le_bytes());
        cola[13..21].copy_from_slice(&n.to_le_bytes());
        b.extend(cola);
    }
    b.extend((tramos.len() as i32).to_le_bytes());
    let pos = |id: i32| nodos.iter().find(|x| x.0 == id).map(|x| (x.2, x.3)).unwrap();
    for (id, a, c, cond, red) in tramos {
        let (p, q) = (pos(*a), pos(*c));
        let mut r = vec![0u8; 43];
        r[..4].copy_from_slice(&id.to_le_bytes());
        r[4..8].copy_from_slice(&a.to_le_bytes());
        r[8..12].copy_from_slice(&c.to_le_bytes());
        r[12..20].copy_from_slice(&((q.0 - p.0).hypot(q.1 - p.1)).to_le_bytes());
        r[20..24].copy_from_slice(&cond.to_le_bytes());
        r[28] = 1;
        r[33] = *red;
        b.extend(r);
    }
    if !suministros.is_empty() {
        let (x, y) = if version == b"RC0300" { (17, 41) } else { (14, 49) };
        b.extend([0u8; 20]);
        b.extend((suministros.len() as i32).to_le_bytes());
        for (nodo, kw, nombre) in suministros {
            b.extend(nodo.to_le_bytes());
            b.extend(0.5f64.to_le_bytes());
            b.extend(kw.to_le_bytes());
            b.extend(vec![1u8; x]);
            b.extend(12.0f64.to_le_bytes());
            cadena(&mut b, nombre);
            b.extend(vec![0u8; y]);
        }
        b.extend(0i32.to_le_bytes()); // sin retenidas
        b.extend((luminarias.len() as i32).to_le_bytes());
        for nodo in luminarias {
            b.extend(nodo.to_le_bytes());
            b.extend([0u8; 28]);
        }
    }
    b.extend([0u8; 64]);
    b
}

#[test]
fn rc0300_sin_etiquetas() {
    let b = sintetico(b"RC0300", &[], &[(1, "", 767390.0, 8453746.0), (2, "", 767390.0, 8453846.0), (4, "", 767490.0, 8453846.0)],
        &[(1, 1, 2, 0, 0), (2, 2, 4, 0, 0)], &[], &[]);
    let r = leer_redcad(&b).unwrap();
    assert_eq!(r.nodos.len(), 3);
    assert_eq!(r.nodos[2].id, 4); // ids no correlativos (nodo borrado)
    assert_eq!((r.tramos[1].desde, r.tramos[1].hasta), (2, 4));
    assert!((r.tramos[0].longitud_m - 100.0).abs() < 1e-9);
    assert!(r.catalogo.is_empty() && r.cargas.is_none());
    let redes: Vec<_> = redes_bt(&r.tramos, &r.seds).into_iter().map(|x| x.1).collect(); // sin marcas MT/BT: una sola red
    assert_eq!(redes.len(), 1);
    let csv = nodos_csv(&r, &redes[0], "3x35+16/25").unwrap();
    assert!(csv.contains("conductores PENDIENTE; cargas PENDIENTE"), "{csv}");
    assert!(csv.contains("\n1,,,,0,0,0,767390.000,8453746.000\n"), "{csv}");
    assert!(csv.contains("\n4,2,100.00,3x35+16/25,0,0,0,"), "{csv}");
}

#[test]
fn rc0303_con_etiquetas() {
    let b = sintetico(b"RC0303", &[], &[(14, "SED", 0.0, 0.0), (15, "P1", 80.0, 0.0), (16, "P1", 80.0, 30.0)],
        &[(23, 14, 15, 0, 0), (24, 15, 16, 0, 0)], &[], &[]);
    let r = leer_redcad(&b).unwrap();
    assert_eq!(r.nodos[0].etiqueta, "SED");
    let csv = nodos_csv(&r, &r.tramos, "C").unwrap();
    // "P1" repetida -> se usa el número
    assert!(csv.contains("\nSED,,,"), "{csv}");
    assert!(csv.contains("\n15,SED,80.00,C,"), "{csv}");
    assert!(csv.contains("\n16,15,30.00,C,"), "{csv}");
}

/// MT 1→2→5; SED A en 2 con BT 2→3→4; SED B en 5 con BT 6→5 (se reorienta desde la SED). Conductores del
/// catálogo (uno con coma en el nombre), lotes, una carga especial y luminarias.
#[test]
fn catalogo_cargas_y_subestaciones() {
    for v in [b"RC0300", b"RC0303", b"RC0306"] {
        let b = sintetico(v, &[("1x16/25", 1.91, 3.53, 0.0, 1), ("NYY 2x2,5", 7.4, 15.1, 0.0, 2), ("3x16+1x16/25", 1.91, 3.553, 3.535, 3)],
            &[(1, "RP", 0.0, 0.0), (2, "", 0.0, 100.0), (3, "", 0.0, 140.0), (4, "", 30.0, 140.0), (5, "", 500.0, 100.0), (6, "", 540.0, 100.0)],
            &[(1, 1, 2, 0, 0), (2, 2, 3, 3, 2), (3, 3, 4, 2, 2), (4, 2, 5, 1, 1), (5, 6, 5, 1, 2)],
            // RC0306 guarda 0,4 kW en los lotes (sin nombre): siguen siendo lotes
            &[(3, 0.4, ""), (3, 0.0, ""), (4, 1.5, "Carga Especial 3ø"), (4, 0.0, ""), (6, 0.0, "")], &[3, 6]);
        let r = leer_redcad(&b).unwrap();
        assert_eq!(r.catalogo.len(), 3);
        let redes: Vec<_> = redes_bt(&r.tramos, &[(5, None), (2, None)]).into_iter().map(|x| x.1).collect();
        assert_eq!(redes.iter().map(|t| t.len()).collect::<Vec<_>>(), [1, 2]); // la MT (red 0 y 1) queda fuera
        let redes = [redes[1].clone(), redes[0].clone()];
        let a = nodos_csv(&r, &redes[0], "X").unwrap();
        assert!(a.starts_with("# Importado de REDCAD: geometría y topología; conductores del proyecto; cargas del proyecto.\n"), "{a}");
        assert!(a.contains("\n2,,,,0,0,0,"), "{a}");
        assert!(a.contains("\n3,2,40.00,3x16+1x16/25,2,0,1,"), "{a}");
        assert!(a.contains("\n4,3,30.00,\"NYY 2x2,5\",1,1.5,0,"), "{a}");
        assert!(!a.contains("\nRP,") && !a.contains("\n5,"), "{a}");
        let bb = nodos_csv(&r, &redes[1], "X").unwrap();
        assert!(bb.contains("\n5,,,,0,0,0,") && bb.contains("\n6,5,40.00,1x16/25,1,0,1,"), "{bb}");
        let c = conductores_csv(&r, &redes.concat(), "P.red").unwrap();
        assert!(c.contains("\n1x16/25,3.53,1.91,,,,,1,REDCAD P.red\n"), "{c}");
        assert!(c.contains("\n\"NYY 2x2,5\",15.1,7.4,,,,,2,REDCAD P.red\n"), "{c}");
        assert!(c.contains("\n3x16+1x16/25,3.553,1.91,,3.535,1.91,,3,REDCAD P.red\n"), "{c}");
    }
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
                let r = leer_redcad(&std::fs::read(&p).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                let (n, t) = (&r.nodos, &r.tramos);
                assert_eq!(t.len() + 1, n.len(), "{}", p.display());
                // casi todas las longitudes coinciden con las coordenadas (algunas se ingresan a mano)
                let xy = |id| n.iter().find(|x| x.id == id).map(|x| (x.este, x.norte)).unwrap();
                let ok = t.iter().filter(|s| { let (a, b) = (xy(s.desde), xy(s.hasta)); ((b.0 - a.0).hypot(b.1 - a.1) - s.longitud_m).abs() < 0.01 }).count();
                assert!(ok * 100 >= t.len() * 95, "{}: {ok}/{}", p.display(), t.len());
                assert!(!r.catalogo.is_empty() && r.cargas.is_some(), "{}", p.display());
                let redes: Vec<_> = redes_bt(t, &r.seds).into_iter().map(|x| x.1).collect();
                for red in &redes {
                    assert!(!nodos_csv(&r, red, "C").unwrap().contains("PENDIENTE"), "{}", p.display());
                }
                // contraste con CaidaTension.xls exportado por REDCAD: lotes y kW de cargas especiales por SED
                if p.ends_with("RedUrbanoRural.red") {
                    let c = r.cargas.as_ref().unwrap();
                    let tot: Vec<(u32, f64)> = redes.iter().map(|red| {
                        let mut ids: Vec<i32> = red.iter().flat_map(|t| [t.desde, t.hasta]).collect();
                        ids.sort();
                        ids.dedup();
                        ids.iter().filter_map(|i| c.get(i)).fold((0, 0.0), |a, k| (a.0 + k.lotes, a.1 + k.kw_ce))
                    }).collect();
                    assert_eq!(tot, [(22, 12.5), (17, 3.5), (23, 9.5), (11, 0.0)]); // S.E. N° 01 a 04
                    let kva: Vec<f64> = r.seds.iter().map(|s| s.1.as_ref().unwrap().kva).collect();
                    assert_eq!(kva, [25.0, 10.0, 15.0, 5.0]); // sin reporte que los traiga: índice desde 1 (ver docs)
                    let p = r.parametros.unwrap();
                    assert_eq!((p.calificacion_kw_lote, p.fs_sp, p.kw_lampara, p.factor_carga), (0.4, 0.5, 0.06, 0.3));
                }
                vistos += 1;
            }
        }
    }
    assert!(vistos > 0);
}
