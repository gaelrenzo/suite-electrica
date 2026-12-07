# Formatos de archivo de ESOLUTIONS (interoperabilidad)

Para abrir en la suite los proyectos hechos con los programas comerciales cuando su licencia
ya no está disponible. Se deducen solo de **archivos de datos** (ejemplos instalados y proyectos
propios, contrastados con los reportes Excel que el mismo programa exportó); no se analizan ni
modifican los ejecutables ni su licencia, y no se copian sus tablas a este repositorio.

Leyenda: ✅ leído y contrastado · ◐ leído, sin reporte para contrastar · ❓ sin descifrar.

## `.red` (REDCAD)

Versiones vistas: `RC0300` (ejemplos 2023), `RC0303` y `RC0306` (proyectos propios; `RC0306` tiene los mismos bloques que `RC0303`). Enteros y reales
little-endian (`i32`, `f64`); cadena = `u8` largo + texto Latin-1.

| Bloque | Contenido | |
|---|---|---|
| Cabecera | `RC03xx`; `f64` en posiciones fijas: +27 calificación (kW/lote), +35 kW por lámpara, +44 factor de simultaneidad SP, +68 fp SP, +76 fp AP, +92 factor de carga; luego títulos y rutas de DXF de plantilla (largo variable) | ✅ +27, +35, +44, +92; ◐ fp |
| Catálogo de transformadores | `i32 n`, y `n` entradas: cadena nombre («37.5kVA-3ø-22,9kV»), `i32`, `f64 kVA`, `i32 fases`, `i32`, `i32`, `f64 kV MT`, `f64 kV BT` (fase-fase: 0,38; 0,44; 0,22), `f64`, 3 cadenas (descripción, tensiones, bloque) | ◐ |
| Catálogo de conductores BT | `i32 n`, y `n` entradas: cadena nombre, cadena código, `i32`, `f64 r`, `f64 r_ap`, `f64 k`, `f64 k_ap`, `i32 fases`, `i32 fases_ap`, `f64` secciones (fase, AP, portante), cadena descripción («Conductor …») | ✅ |
| Nodos | `i32 n`, y `n` registros: `i32 id` (creciente; puede saltar números), cadena `etiqueta` (vacía en RC0300 y en postes BT), y 116 bytes: `i32 código`, `u8 tipo`, `f64 este`, `f64 norte`, `f64 cota`, … | ✅ coordenadas, ❓ resto |
| Tramos | `i32 m`, y `m` registros de 43 bytes: `i32 id`, `i32 desde` (padre), `i32 hasta` (hijo), `f64 longitud (m)`, +20 `i32 conductor` (índice desde 1 en el catálogo; 0 = sin BT), +24 `i32` ❓ (¿conductor MT?), +33 `u8 red` (2 = BT; 0 y 1 = MT) | ✅ |
| Alimentadores y subestaciones | Entre los tramos y los suministros. Alimentadores: `i32 n` y registros de 41 bytes (nodo, …, kV). Subestaciones: `i32 n` y registros `i32 nodo`, `i32 n.º` (desde 0), `u8`, `i32 c` y `c` circuitos `[i32, i32 k, k × i32]`, `i32 m` y `m` × `[i32, f64]`, `f64`, `i32 transformador` (índice desde 1), 2 `f64`. La lista termina justo donde empiezan los suministros | ✅ nodo, ◐ transformador |
| Suministros | `i32 n`, y `n` registros: `i32 nodo`, `f64 ángulo`, `f64 kW`; es carga especial (kW ya con su factor) si tiene nombre, y lote de servicio particular si no (`RC0306` guarda 0,4 kW también en los lotes), X bytes, `f64 distancia de acometida`, cadena nombre (cargas especiales), Y bytes. X, Y = 17, 41 en RC0300 y 14, 49 en RC0303 | ✅ RC0303, ◐ RC0300 |
| Retenidas | `i32 n`, y `n` registros de 24 bytes: `i32 nodo`, `f64 ángulo`, `i32 tipo`, `f64` | ◐ (solo se usan para ubicar lo siguiente) |
| Luminarias | `i32 n`, y `n` registros de 32 bytes que empiezan con `i32 nodo` | ✅ |
| Resto | armados | ❓ |

Como la cabecera tiene largo variable, el lector busca cada tabla y la acepta solo si sus
referencias a nodos son válidas: la de nodos, si la de tramos que le sigue apunta a nodos
existentes; la de suministros, si detrás vienen retenidas y luminarias válidas (se toma la cadena
con más suministros, porque las listas vacías dan falsos positivos).

**Redes BT:** un tramo es BT si tiene conductor BT y su marca de red es 2 (con 1 o 2, en
`Localidad 01` y `03` las redes de 3 subestaciones quedaban unidas por la MT). Cada grupo de
tramos BT conectados es la red de una subestación, en el orden de la lista de subestaciones y
con los tramos orientados desde ella; los tramos de MT quedan fuera.

**Transformador:** índice desde 1. Es el único que encaja en `MT-BT Urbanizacion 01.red`
(catálogo de 24 entradas, usa el 24), da el sistema que reporta REDCAD en `RedUrbanoRural.red`
(S.E. 01 trifásica 380/220 V; las demás 440/220 V) y, en un proyecto propio `RC0306`, da el
mismo transformador que su `ResumenGeneral.xls` («100kVA-3øE-22,9kV»). Un falso positivo de la
búsqueda (entradas con kVA ≈ 1e-314) se descarta exigiendo kVA ≥ 0,5, kV MT ≥ 1 y kV BT ≥ 0,1.

**Verificación:**

- 7 archivos, 892 nodos, 885 tramos: siempre `m = n − 1`, una sola raíz y cada nodo con un único
  tramo de llegada. En 880 tramos la longitud guardada es igual a la distancia entre coordenadas
  (±0,01 m); los otros 5 tienen longitud ingresada a mano, y se respeta la guardada.
- `RedUrbanoRural.red` (RC0303) contra los reportes que REDCAD exportó del mismo proyecto:
  conductor de 95/95 tramos igual a `PlanillaRS.xls`; lotes, cargas especiales (cantidad y kW) y
  luminarias de 65/65 postes iguales a `CaidaTension.xls`; 4 subestaciones con los mismos
  totales (lotes / kW de cargas especiales: 22/12,5, 17/3,5, 23/9,5 y 11/0); R, K y K de AP de
  los 5 conductores usados iguales a las columnas del reporte.
- Ejemplos RC0300 (sin reporte del mismo proyecto): las listas se leen enteras con nodos válidos
  en los 6 archivos, pero los valores no se han podido contrastar.

**Importación:** `gridcraft importar archivo.red`, o abrir el `.red` en la app («Abrir red…» o
`suite-electrica archivo.red`). Se crea `<nombre>_gridcraft/` junto al original (que no se
modifica). La 1.ª subestación queda en `red.json` + `nodos.csv`; las demás en `red_SED<k>.json` +
`nodos_SED<k>.csv`. `conductores_bt.csv` lleva los conductores usados con R, K y fases tal como
los guarda el proyecto, con su fuente. Cada `red*.json` lleva la tensión (fase-fase y fase-neutro)
y los kVA de su transformador, y la calificación por lote, factores y factor de carga del
proyecto, con su fuente. Si la carpeta ya existe se abre esa sin reimportar, para no perder lo
editado.

Código: `motor/src/esolutions.rs` (Rust) y `suite_electrica/gridcraft/redcad.py` (Python, mismo
resultado byte a byte). Pruebas: `motor/tests/esolutions.rs`, `tests/test_redcad.py`.

## Pendiente

- `.red`: armados, campo +24 del tramo y la MT (conductor, estructuras); contrastar los kVA y los
  fp con un reporte que los traiga.
- `.len` (REDLIN, cabecera `RL0070`) y `.top` (TOPOMAGIC, `TM0020`): misma técnica (pares
  este/norte en `f64` con paso fijo), aún no implementada.
