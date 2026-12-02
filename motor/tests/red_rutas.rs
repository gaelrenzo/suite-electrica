//! Red BT colocada sobre rutas dadas (calles en T): sigue las rutas, alcanza todos los lotes con
//! acometida ≤ larga, vanos ≤ máximo, árbol conexo desde la SED y extensión para el lote lejano.

use suite_motor::red::{distribuir_en_rutas, ParamAutodistribucion};

#[test]
fn red_sobre_rutas_en_t() {
    // calle principal oeste-este de 200 m y una calle al norte que nace a 1 m de ella (unión en T)
    let rutas = vec![vec![[0.0, 0.0], [200.0, 0.0]], vec![[100.0, 1.0], [100.0, 150.0]]];
    let mut lotes: Vec<[f64; 2]> = Vec::new();
    for x in (10..=190).step_by(30) {
        lotes.push([x as f64, 12.0]);
        lotes.push([x as f64, -12.0]);
    }
    for y in (30..=140).step_by(40) {
        lotes.push([112.0, y as f64]);
        lotes.push([88.0, y as f64]);
    }
    lotes.push([160.0, 60.0]); // a 60 m de cualquier ruta → extensión de red
    let p = ParamAutodistribucion::default();
    let nodos = distribuir_en_rutas(&rutas, &lotes, [100.0, -3.0], &p).unwrap();

    let d = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let pos = |n: &suite_motor::red::Nodo| [n.este.unwrap(), n.norte.unwrap()];
    assert_eq!(nodos[0].nodo, "SED");
    assert_eq!(pos(&nodos[0]), [100.0, 0.0], "SED insertada en la ruta más cercana");
    // árbol conexo: cada padre aparece antes que su hijo
    for (i, n) in nodos.iter().enumerate().skip(1) {
        let j = nodos.iter().position(|m| m.nodo == n.padre).expect("padre existe");
        assert!(j < i);
        assert!(n.longitud_m <= p.vano_max_m + 1e-6, "{} vano {}", n.nodo, n.longitud_m);
        assert!((n.longitud_m - d(pos(n), pos(&nodos[j]))).abs() < 0.01);
    }
    // todos los lotes asignados y cada uno a ≤ 30 m de algún poste
    assert_eq!(nodos.iter().map(|n| n.lotes).sum::<f64>(), lotes.len() as f64);
    for l in &lotes {
        assert!(nodos.iter().any(|n| d(pos(n), *l) <= p.acometida_larga_m), "lote {l:?} sin poste");
    }
    // salvo la extensión, los postes están sobre las rutas
    let sobre_ruta = |q: [f64; 2]| q[1].abs() < 0.01 || ((q[0] - 100.0).abs() < 0.01 && q[1] >= 0.0);
    let fuera: Vec<_> = nodos.iter().filter(|n| !sobre_ruta(pos(n))).collect();
    assert_eq!(fuera.len(), 1, "una sola extensión de red");
    assert!((d(pos(fuera[0]), [160.0, 60.0]) - p.acometida_corta_m).abs() < 0.01, "extensión deja el lote a 15 m");
    // sin postes a menos de 12 m de su padre salvo que la fusión no sea posible
    assert!(nodos.iter().skip(1).filter(|n| n.longitud_m < 12.0).count() <= 1);
    // la calle norte termina donde está el último lote (poda): nada más allá de y = 140 + 30
    assert!(nodos.iter().all(|n| pos(n)[1] <= 140.0));
    assert!(distribuir_en_rutas(&rutas, &[], [0.0, 0.0], &p).is_err());
    assert!(distribuir_en_rutas(&[], &lotes, [0.0, 0.0], &p).is_err());
}
