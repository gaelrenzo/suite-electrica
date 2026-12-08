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
    assert_eq!(nombres, ["red_nueva", "red_abrir", "red_calcular", "red_revisar", "red_exportar"]);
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
