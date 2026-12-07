# Formatos de archivo de ESOLUTIONS (interoperabilidad)

Para abrir en la suite los proyectos hechos con los programas comerciales cuando su licencia
ya no está disponible. Se deducen solo de **archivos de datos** (ejemplos instalados y proyectos
propios); no se analizan ni modifican los ejecutables ni su licencia, y no se copian sus tablas.

Leyenda: ✅ leído y probado · ❓ sin descifrar.

## `.red` (REDCAD) — ✅ nodos y tramos

Versiones vistas: `RC0300` (ejemplos 2023) y `RC0303` (proyecto propio). Enteros y reales
little-endian (`i32`, `f64`); cadenas cortas = `u8` largo + texto Latin-1.

| Bloque | Contenido |
|---|---|
| Cabecera | `RC03xx`, parámetros del proyecto, títulos y rutas de DXF de plantilla (largo variable) |
| Nodos | `i32 n`, y `n` registros: `i32 id` (creciente; puede saltar números), cadena `etiqueta` (vacía en RC0300), y 116 bytes: `i32 código`, `u8 tipo`, `f64 este`, `f64 norte`, `f64 cota`, … ❓ |
| Tramos | `i32 m`, y `m` registros de 43 bytes: `i32 id`, `i32 desde` (padre), `i32 hasta` (hijo), `f64 longitud (m)`, … ❓ (byte +28: indicador 0/1 ❓) |
| Resto | ❓ (conductores, cargas, armados, luminarias) |

Como la cabecera tiene largo variable, el lector busca la tabla de nodos y solo la acepta si la
tabla de tramos que le sigue apunta a nodos existentes.

**Verificación (7 archivos, 892 nodos, 885 tramos):** siempre `m = n − 1`, una sola raíz y cada
nodo con un único tramo de llegada (red radial orientada desde la SED). En 880 tramos la
longitud guardada es igual a la distancia entre coordenadas (±0,01 m); los otros 5 tienen
longitud ingresada a mano, y se respeta la guardada.

**Importación:** `gridcraft importar archivo.red`, o abrir el `.red` en la app («Abrir red…»,
doble clic o `suite-electrica archivo.red`). Se crea `<nombre>_gridcraft/` junto al original
(que no se modifica) con `red.json`, `nodos.csv` y `conductores_bt.csv`. Si la carpeta ya existe
se abre esa sin reimportar, para no perder lo editado. Conductores y cargas quedan
`PENDIENTE` y la red muestra el aviso hasta que se completen.

Código: `motor/src/esolutions.rs` (Rust) y `suite_electrica/gridcraft/redcad.py` (Python, mismo
resultado byte a byte). Pruebas: `motor/tests/esolutions.rs`, `tests/test_redcad.py`.

## Pendiente

- `.red`: conductor por tramo, cargas por nodo, MT/BT, armados (bloque que sigue a los tramos).
- `.len` (REDLIN, cabecera `RL0070`) y `.top` (TOPOMAGIC, `TM0020`): misma técnica (pares
  este/norte en `f64` con paso fijo), aún no implementada.
