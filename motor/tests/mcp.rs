//! `suite-electrica mcp`: el servidor para agentes IA responde por stdio, crea una red de
//! plantilla, la calcula, la revisa y la exporta; y con el ejemplo de REDCAD (si está instalado)
//! importa el `.red`.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

fn sesion(mensajes: &[Value]) -> Vec<Value> {
    let mut p = Command::new(env!("CARGO_BIN_EXE_suite-electrica"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut entrada = p.stdin.take().unwrap();
    for m in mensajes {
        writeln!(entrada, "{m}").unwrap();
    }
    drop(entrada); // EOF: el servidor termina
    let r = BufReader::new(p.stdout.take().unwrap()).lines().map(|l| serde_json::from_str(&l.unwrap()).unwrap()).collect();
    assert!(p.wait().unwrap().success());
    r
}

fn llamar(id: u32, nombre: &str, args: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": nombre, "arguments": args}})
}

/// Texto devuelto por la herramienta, como JSON; falla si la herramienta dio error.
fn salida(r: &Value) -> Value {
    let res = &r["result"];
    let t = res["content"][0]["text"].as_str().unwrap();
    assert!(res.get("isError").is_none(), "{t}");
    serde_json::from_str(t).unwrap()
}

#[test]
fn red_de_plantilla_por_mcp() {
    let dir = std::env::temp_dir().join(format!("suite_mcp_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let salidas = dir.join("salidas");
    std::fs::create_dir_all(&salidas).unwrap();
    let r = sesion(&[
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        llamar(3, "red_calcular", json!({})),
        llamar(4, "red_nueva", json!({"carpeta": dir.join("red").to_str().unwrap()})),
        llamar(5, "red_calcular", json!({"detalle": true})),
        llamar(6, "red_revisar", json!({})),
        llamar(7, "red_exportar", json!({"carpeta": salidas.to_str().unwrap()})),
        json!({"jsonrpc": "2.0", "id": 8, "method": "no/existe"}),
        json!("no es un objeto"),
    ]);
    assert_eq!(r.len(), 9, "la notificación no se responde: {r:?}");
    assert_eq!(r[0]["result"]["serverInfo"]["name"], "suite-electrica");
    let nombres: Vec<&str> = r[1]["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    for n in ["red_nueva", "red_abrir", "red_nodo_editar", "red_exportar", "linea_abrir", "linea_exportar", "presu_nuevo", "presu_exportar"] {
        assert!(nombres.contains(&n), "falta {n}: {nombres:?}");
    }
    assert_eq!(r[2]["result"]["isError"], true, "sin red abierta no se calcula");

    let c = salida(&r[4]);
    assert!(c["resumen"]["M.D. total (kW)"].as_f64().unwrap() > 0.0, "{c}");
    assert!(c["resumen"]["%ΔV máx."].as_f64().is_some(), "{c}");
    assert!(!c["tramos"].as_array().unwrap().is_empty());
    assert!(salida(&r[5]).is_array());
    let archivos = salida(&r[6]);
    for n in ["caida_tension.xlsx", "plano_red.dxf", "red.kml"] {
        assert!(salidas.join(n).is_file(), "falta {n}: {archivos}");
    }
    assert_eq!(r[7]["error"]["code"], -32601);
    assert_eq!(r[8]["error"]["code"], -32600);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn importa_red_de_redcad_por_mcp() {
    let origen = std::path::Path::new(r"C:\esolutions\_comparacion\redcad\RedUrbanoRural.red");
    if !origen.exists() {
        eprintln!("sin {} (demo de REDCAD): se omite", origen.display());
        return;
    }
    let dir = std::env::temp_dir().join(format!("suite_mcp_red_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let copia = dir.join("RedUrbanoRural.red");
    std::fs::copy(origen, &copia).unwrap();
    let r = sesion(&[llamar(1, "red_abrir", json!({"ruta": copia.to_str().unwrap()}))]);
    let c = salida(&r[0]);
    assert!(c["resumen"]["M.D. total (kW)"].as_f64().unwrap() > 0.0, "{c}");
    assert!(dir.join("RedUrbanoRural_gridcraft").join("red.json").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

fn error(r: &Value) -> String {
    assert_eq!(r["result"]["isError"], true, "se esperaba error: {r}");
    r["result"]["content"][0]["text"].as_str().unwrap().to_string()
}

#[test]
fn edita_postes_y_guarda() {
    let dir = std::env::temp_dir().join(format!("suite_mcp_edit_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let red = dir.join("red");
    let r = sesion(&[
        llamar(1, "red_nueva", json!({"carpeta": red.to_str().unwrap()})),
        llamar(2, "red_poste_agregar", json!({"padre": "N8", "este": 389875.0, "norte": 8250000.0})),
        llamar(3, "red_nodo_editar", json!({"nodo": "N4", "lotes": 10})),
        llamar(4, "red_nodo_editar", json!({"nodo": "N6", "norte": 8250086.0})),
        llamar(5, "red_poste_eliminar", json!({"nodo": "N5"})),
        llamar(6, "red_poste_eliminar", json!({"nodo": "N4"})),
        llamar(7, "red_nodo_editar", json!({"nodo": "N2", "foo": 1})),
        llamar(8, "red_guardar", json!({})),
    ]);
    let nuevo = salida(&r[1]);
    assert_eq!(nuevo["padre"], "N8");
    assert!((nuevo["longitud_m"].as_f64().unwrap() - 40.0).abs() < 1e-6, "vano medido en planta: {nuevo}");
    assert_eq!(salida(&r[2])["lotes"], 10.0);
    assert!((salida(&r[3])["longitud_m"].as_f64().unwrap() - 56.0).abs() < 1e-6, "mover ajusta el vano");
    assert!(error(&r[4]).contains("derivaciones"));
    salida(&r[5]);
    assert!(error(&r[6]).contains("foo"));
    salida(&r[7]);

    // lo guardado se vuelve a leer
    let r = sesion(&[llamar(1, "red_abrir", json!({"ruta": red.join("red.json").to_str().unwrap()})), llamar(2, "red_nodos", json!({}))]);
    let n: Vec<String> = salida(&r[1]).as_array().unwrap().iter().map(|x| x["nodo"].as_str().unwrap().to_string()).collect();
    assert_eq!(n.len(), 9, "{n:?}");
    assert!(!n.contains(&"N4".to_string()) && n.contains(&nuevo["nodo"].as_str().unwrap().to_string()), "{n:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn linea_y_presupuesto_por_mcp() {
    let dir = std::env::temp_dir().join(format!("suite_mcp_lp_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let sel = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("archivos").join("documento_irregular.sel");
    let d = dir.to_str().unwrap();
    let r = sesion(&[
        llamar(1, "linea_exportar", json!({"carpeta": d})),
        llamar(2, "linea_abrir", json!({"ruta": sel.to_str().unwrap()})),
        llamar(3, "linea_calcular", json!({"detalle": true})),
        llamar(4, "linea_exportar", json!({"carpeta": d})),
        llamar(5, "presu_calcular", json!({})),
        llamar(6, "presu_nuevo", json!({"carpeta": dir.join("presu").to_str().unwrap()})),
        llamar(7, "presu_exportar", json!({"carpeta": d})),
    ]);
    error(&r[0]);
    let c = salida(&r[2]);
    let n = c["estructuras"].as_u64().unwrap();
    assert!(n >= 2 && c["detalle_estructuras"].as_array().unwrap().len() as u64 == n, "{c}");
    assert_eq!(c["detalle_vanos"].as_array().unwrap().len() as u64, c["vanos"].as_u64().unwrap());
    salida(&r[3]);
    for f in ["perfil_linea.dxf", "planilla_estructuras.xlsx", "memoria_calculo.pdf", "presupuesto.xlsx"] {
        assert!(dir.join(f).is_file(), "falta {f}");
    }
    error(&r[4]);
    let p = salida(&r[5]);
    let total = p["resumen"].as_array().unwrap().iter().find(|f| f["rubro"] == "TOTAL").expect("fila TOTAL");
    assert!(total["total"].as_f64().unwrap() > 0.0, "{p}");
    salida(&r[6]);
    let _ = std::fs::remove_dir_all(&dir);
}
