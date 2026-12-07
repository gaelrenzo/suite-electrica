//! Simbología de GridCraft en planta: retenidas, pastorales, luminarias y tipo de poste
//! (`red::simbolos_red`) y su dibujo en el DXF (`dxf::simbologia_red`).

use suite_motor::dxf::{simbologia_red, Dxf};
use suite_motor::red::{aci_rgb, circuitos, leer_tablas, simbolos_red, trazos_acometidas, trazos_redcad, Red, Trazo};

fn red() -> Red {
    // SED(0,0) → 01(30,0) → 02(60,0) → 03(60,30): 01 en alineamiento, 02 en ángulo de 90°,
    // 03 terminal
    let nodos = "nodo,padre,longitud_m,conductor,lotes,kw_ce,lamparas,armado,soporte,n_soportes,pat,caja,pastoral,retenida,n_retenidas,conectores,acometidas,este,norte
SED,,,,0,0,0,,,,,,,,,,,0,0
01,SED,30,3x16,1,0,1,E1,8/200,1,PAT-1,,AG,,,,,30,0
02,01,30,3x16,1,0,0,E6,8/300,2,,,,RI-BT,1,,,60,0
03,02,30,3x16,1,0,2,E5,8/200,1,,,AG,RV-BT,2,,,60,30
";
    let (n, c) = leer_tablas(nodos, "formacion,k_ohm_km,r_ohm_km\n3x16,3.553,1.91\n").unwrap();
    Red {
        nombre: "s".into(),
        sistema: "3F".into(),
        tension_v: 380.0,
        nodos: n,
        conductores: c,
        calificacion_kw_lote: 0.0,
        fs_sp: 1.0,
        fp_sp: 1.0,
        fs_ce: 1.0,
        kw_lampara: 0.0,
        fs_ap: 1.0,
        fp_ap: 1.0,
        tension_ap_v: None,
        tension_fn_v: None,
        caida_max_pct: 0.0,
        perdidas_max_pct: 0.0,
        factor_carga: 0.0,
        transformador_kva: 0.0,
        factor_sobrecarga: 1.0,
        tabla_fs: Vec::new(),
        fuentes: Default::default(),
    }
}

fn cerca(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

#[test]
fn geometria_de_los_simbolos() {
    let r = red();
    assert!(r.nodos.iter().all(|n| n.este.is_some()), "el CSV debe traer coordenadas");
    let s = simbolos_red(&r, 1.0);
    assert_eq!(s.sed, Some([0.0, 0.0]));
    // 02 en ángulo (vecinos hacia -x y +y): retenida hacia afuera del ángulo, (1,-1)/√2 · 3
    let k = 3.0 * std::f64::consts::FRAC_1_SQRT_2;
    assert_eq!(s.retenidas.len(), 3);
    assert!(cerca(s.retenidas[0][0], [60.0, 0.0]) && cerca(s.retenidas[0][1], [60.0 + k, -k]));
    // 03 terminal (vecino hacia -y): dos retenidas en prolongación del vano, ±12,5°
    for (ret, signo) in s.retenidas[1..].iter().zip([-1.0, 1.0]) {
        let (dx, dy) = (ret[1][0] - 60.0, ret[1][1] - 30.0);
        assert!((dx.hypot(dy) - 3.0).abs() < 1e-9);
        assert!((dx.atan2(dy).to_degrees() + signo * 12.5).abs() < 1e-9, "{dx} {dy}");
    }
    // 01 en alineamiento: pastoral perpendicular al vano; 03: opuesto a la retenida
    assert_eq!(s.pastorales.len(), 2);
    assert!(cerca(s.pastorales[0][1], [30.0, -1.5]));
    assert!(cerca(s.pastorales[1][1], [60.0, 28.5]));
    assert_eq!(s.luminarias.iter().map(|l| l.1).collect::<Vec<_>>(), vec![1.0, 2.0]);
    let tipos: Vec<&str> = s.tipos.iter().map(|t| t.1.as_str()).collect();
    assert_eq!(tipos, vec!["8/200", "2x8/300", "8/200"]);
    // convención REDCAD: postes sin la SED, retenida de 03 vertical, PAT en 01 perpendicular a la
    // pastoral, fin de circuito en 03 con la dirección del vano 02→03
    assert_eq!(s.postes.len(), 3);
    assert_eq!(s.ret_vertical, vec![false, true, true]);
    assert_eq!(s.pat.len(), 1);
    assert!(cerca(s.pat[0][0], [30.0, 0.0]) && cerca(s.pat[0][1], [28.0, 0.0]) || cerca(s.pat[0][1], [32.0, 0.0]), "{:?}", s.pat);
    assert_eq!(s.fines, vec![([60.0, 30.0], [0.0, 1.0])]);
    let t = trazos_redcad(&s, 1.0);
    let n = |c: &str| t.iter().filter(|x| x.0 == c).count();
    assert_eq!(n("R_POSTE_S"), 3);
    assert_eq!(n("R_SUBEST"), 2, "monoposte: un círculo y el triángulo");
    assert_eq!(n("R_RETENIDA_RS"), 6, "línea + semicírculo o barra por retenida");
    assert_eq!(n("R_PTIERRA"), 4, "trazo y tres rayas");
    assert_eq!(n("R_PASTORAL"), 8, "línea, X y luminaria por pastoral");
    assert!(t.iter().any(|x| x.0 == "R_FIN_CIRCUITO" && matches!(x.1, Trazo::Relleno(_))));
    // circuitos: un solo hijo de la SED → todo es el circuito 0
    assert!(circuitos(&r).values().all(|&k| k == 0) && circuitos(&r).len() == 3);
    // acometida: línea del poste al lote y flecha con la punta en el lote; poste inexistente se omite
    let lotes = vec![("C1".to_string(), "01".to_string(), [30.0, 10.0]), ("C2".to_string(), "XX".to_string(), [0.0, 9.0])];
    let a = trazos_acometidas(&r, &lotes, 1.0);
    assert_eq!(a.len(), 2);
    assert_eq!(a[0], ("R_ACOMETIDA", Trazo::Linea(vec![[30.0, 0.6], [30.0, 10.0]])));
    assert!(matches!(&a[1].1, Trazo::Relleno(v) if cerca(v[1], [30.0, 10.0])));
    // colores ACI de REDCAD
    assert_eq!(aci_rgb(1), [255, 0, 0]);
    assert_eq!(aci_rgb(90), [0, 255, 0]);
    assert_eq!(aci_rgb(220), [255, 0, 191]);
    assert_eq!(aci_rgb(172), [0, 0, 166]);
    assert_eq!(aci_rgb(11), [255, 128, 128]);
}

#[test]
fn dxf_con_capas_y_leyenda() {
    let r = red();
    let mut d = Dxf::nuevo();
    d.linea("RED", [0.0, 0.0], [60.0, 30.0]);
    simbologia_red(&mut d, &r, 2.0, &[("C1".into(), "01".into(), [30.0, 10.0])]);
    let t = d.contenido();
    for capa in ["R_SUBEST", "R_RETENIDA_RS", "R_PASTORAL", "R_POSTE_S", "R_PTIERRA", "R_FIN_CIRCUITO", "R_ACOMETIDA", "R_LEYENDA"] {
        assert!(t.contains(capa), "falta la capa {capa}");
    }
    assert!(t.contains("SOLID"), "flechas y fin de circuito rellenos");
    for txt in ["LEYENDA", "Retenida inclinada", "Puesta a tierra", "Acometida domiciliaria", "2x8/300", "2L"] {
        assert!(t.contains(txt), "falta el texto {txt}");
    }
}
