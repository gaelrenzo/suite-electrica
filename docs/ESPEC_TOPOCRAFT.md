# Especificación de TopoCraft

Versión del 10/12/2026. Motor: Rust (`motor/`).

## Resumen y alcance

TopoCraft ya existe: es el módulo de topografía del repositorio [gaelrenzo/suite-electrica](https://github.com/gaelrenzo/suite-electrica) (versión 0.2.6 de prueba, último commit del 07/12/2026). Esta especificación fija su comportamiento actual como contrato y ordena lo que falta para igualar a TOPOMAGIC, para que Codex, Claude Code o Gemini CLI trabajen sobre él sin romperlo.

Decisión de motor (confirmada por Renzo el 10/12/2026): el repositorio decidió el 13/11/2026 reescribir la suite en Rust (`motor/`) y dejar la versión Python (`suite_electrica/`) congelada como referencia en la etiqueta `python-referencia-v1`. Esta especificación sigue esa decisión, que es posterior al acuerdo de usar Python.

**Alcance**

- Importar levantamientos: CSV/TXT, DXF, KML, GPX, MapSource, Excel RLT, TPG y relieve SRTM `.hgt`.
- Limpiar puntos: inválidos, duplicados, conflictos de cota y cotas atípicas, con reporte.
- Triangular (TIN de Delaunay), dibujar curvas de nivel y sacar el perfil longitudinal del eje.
- Editar rutas: invertir, cortar, unir, empalmar; proyectar puntos sobre el eje.
- Catastro: predios afectados por la faja de servidumbre; numeración y validación de viviendas.
- Entregar plano y perfil en DXF, PDF y Excel; puntos en CSV; KML; TPG para REDLIN.
- Pasar el perfil a LineCraft dentro del mismo proyecto `.sel`.

**No-objetivos**

- No copiar código, tablas, bloques ni datos de TOPOMAGIC, ni tocar su ejecutable, licencia o activación. Solo se leen formatos de datos del propio usuario para abrir sus proyectos.
- No ser un CAD general: la edición libre del dibujo queda en el visor externo (CADCraft u otro).
- No escribir el formato nativo `.top`.
- No ubicar postes ni hacer cálculo mecánico: eso es LineCraft.
- No descargar datos de internet en las etapas 1 a 3 (SRTM solo desde archivo local).
- No trabajar fuera de UTM WGS84, zonas 17S, 18S y 19S.

## Flujos de usuario

El flujo principal es el de una línea primaria rural de 22,9 kV: de los puntos de campo al perfil que usa LineCraft. Todos los flujos guardan en un solo archivo `.sel`.

**F1. Línea primaria desde levantamiento (principal)**

1. Nuevo proyecto; elegir zona UTM (17S, 18S o 19S; Puno = 19S).
2. Importar puntos (CSV de estación total o GPS). La app detecta separador, coma decimal y orden PENZD o PNEZD.
3. Leer el reporte de limpieza: inválidos, duplicados, conflictos y atípicos. Decidir si se quitan los atípicos.
4. Importar el eje (DXF, KML o Excel RLT) o, desde el hito 2, dibujarlo en planta.
5. Procesar (F5): TIN, curvas de nivel y perfil con estaciones cada 20 m.
6. Revisar plano y perfil en pantalla; abrir el DXF en el visor externo si hace falta.
7. Exportar: plano DXF, perfil DXF, PDF y Excel, puntos CSV, KML y TPG.
8. Pasar a LineCraft con el mismo `.sel`.

**F2. Perfil heredado de REDLIN o TOPOMAGIC**

1. Importar el RLT (hoja ACUMULADA/ANGULO, elegir ruta) o el `.tpg`.
2. El perfil entra sin nube de puntos; si el RLT trae coordenadas de vértices, se usan.
3. Seguir con LineCraft.

**F3. Catastro y viviendas**

1. Importar predios (DXF de polilíneas cerradas; desde el hito 3, polígonos KML).
2. Fijar el ancho de la faja de servidumbre con su fuente.
3. Obtener la tabla de predios afectados y numerar o validar viviendas.

**F4. Relieve sin levantamiento (referencial)**

1. Cargar una hoja SRTM `.hgt` local.
2. La app conserva solo los puntos a 300 m o menos del eje.
3. Todo plano o perfil hecho así se rotula REFERENCIAL: no reemplaza un levantamiento.

**F5. Agente o línea de comandos**

1. `suite-electrica.exe mcp` expone herramientas de TopoCraft (hito 2) para que un agente importe, procese y exporte sin interfaz.
2. Mismas reglas y mismos resultados que la app.

## Módulos funcionales

Los ocho módulos de TopoCraft ya existen y tienen pruebas en Rust; lo que falta en cada uno está en la columna Estado. Las fórmulas y fuentes de cada cálculo están en [`docs/topocraft.md`](topocraft.md); un agente no las cambia sin actualizar ese documento y su prueba.

| Módulo | Qué hace | Código Rust | Estado |
| --- | --- | --- | --- |
| T1 Importación | Lee CSV/TXT, DXF, KML, GPX, MapSource, Excel RLT, TPG, `.hgt`; autodetecta separador y orden PENZD/PNEZD; rechaza grados donde se esperan metros | `entrada.rs`, `utm.rs` | Hecho. Falta: importar varios archivos a la vez, polígonos KML, `.top`, GeoTIFF |
| T2 Limpieza | Inválidos, duplicados (1 mm), conflictos de cota, atípicos por plano local de 8 vecinos (\|r\| > máx(0,5 m; 5·s)) con grilla espacial | `entrada.rs` (`limpiar`, `detectar_atipicos`) | Hecho |
| T3 TIN y curvas | Delaunay con `spade`, descarte de lados largos, interpolación baricéntrica, curvas mayores cada N | `tin.rs` | Hecho. Falta: curvas desde DEM ráster, rótulos de cota |
| T4 Eje y perfil | Progresivas, vértices, estaciones cada `paso`, cruces con aristas del TIN; formato km+mmm.dd | `geo.rs` | Hecho |
| T5 Rutas | Invertir, cortar, unir, empalmar; proyectar puntos (progresiva, distancia, lado I/D) | `geo.rs`, `documento.rs` | Hecho. Falta: crear rutas y vértices en planta, unir en T al importar |
| T6 Edición de puntos | Tabla editable; trasladar, rotar, elevar | `documento.rs`, `app/otros.rs` | Hecho. Falta: seleccionar e insertar en planta |
| T7 Catastro | Predios en la faja, numeración y validación de viviendas | `catastro.rs` | Hecho |
| T8 Salidas | Plano y perfil DXF R12, perfil PDF a escala, Excel, CSV, KML, TPG | `dxf.rs`, `pdf.rs`, `salidas.rs`, `kml.rs` | Hecho. Falta: lámina con guitarra, bloques del usuario |

**Funciones de TOPOMAGIC que faltan** (del manual de usuario, según [`docs/COMPARACION_ESOLUTIONS.md`](COMPARACION_ESOLUTIONS.md)): ortofotos georreferenciadas como fondo (§4.4), vías (§6.5–6.7), códigos de campo y CTU (§8–9), selección en planta (§5), perfil desde geoservidor con descarga (§7.16) y medición en TopoCraft (§6.8). No se encontró una página pública del fabricante que describa TOPOMAGIC; esta lista sale de los capítulos del manual citados en el repositorio.

**Fuera de TopoCraft, pero conectado**: el visor externo de DXF (sección Arquitectura) y el servidor MCP, que hoy expone GridCraft, LineCraft y PresuCraft pero ninguna herramienta de TopoCraft.

## Formatos de entrada y salida

Todas las coordenadas son UTM WGS84 en metros y las cotas en m s. n. m.; lo que llegue en grados se convierte solo si el formato es geográfico (KML, GPX). Cada lector devuelve `Vec<Punto>` y, si aplica, `Vec<Ruta>`; ante un archivo problemático da un error claro o un aviso, nunca un fallo de programa.

**Entradas**

| Formato | Contenido aceptado | Reglas |
| --- | --- | --- |
| CSV / TXT de levantamiento | `punto,este,norte,cota,descripcion`; separador `,` `;` o tabulador; coma decimal; con o sin encabezado | Sin encabezado: orden PENZD, o PNEZD si la mediana del Este supera 1e6 m. BOM UTF-8 se ignora. Más del 50 % de pares en rango de grados = error «parecen geográficas» |
| DXF ASCII | POINT, POLYLINE/VERTEX 3D, LWPOLYLINE con elevación (código 38) | Filtro opcional por capa. Curvas de nivel con elevación sirven como puntos. DXF binario no se admite |
| KML / GPX | Puntos y rutas | Se proyectan a la zona UTM del proyecto |
| TXT MapSource | Waypoints | Autodetectado por cabecera |
| Excel RLT | Hoja UTM (puntos + rutas) o ACUMULADA/ANGULO (perfil) | Si hay varias rutas, el usuario elige una |
| TPG | Perfil tabular formato 2 de REDLIN | Latin-1, tabulado |
| SRTM `.hgt` | Malla de 1 hoja | Solo puntos a ≤ 300 m del eje; resultado REFERENCIAL |

Ejemplo mínimo de CSV (zona 19S, Puno):

```csv
punto,este,norte,cota,descripcion
P1,389996.685,8247997.894,3799.945,TN
P2,390002.410,8248015.657,3799.911,TN
P3,389996.753,8248029.465,3799.456,BM
```

**Salidas**

| Archivo | Contenido | Detalle |
| --- | --- | --- |
| `plano.dxf` | Planta | DXF R12 ASCII, unidades m; capas `PUNTOS`, `TIN`, `CURVAS_MAYORES`, `CURVAS_MENORES`, `EJE`; curvas como polilíneas con elevación; lámina y cajetín propios o `plantilla_lamina.dxf` del usuario |
| `perfil.dxf` | Perfil | Capa `PERFIL`; x = progresiva, y = (z − z_ref) · exageración (10 por defecto) |
| `perfil.pdf` | Perfil a escala real | Imprimir al 100 %; escala H normalizada (1:500 a 1:100 000) con ancho ≤ 900 mm, V = H/10 |
| `perfil.xlsx` | Hojas `Perfil` y `Datos` | Columnas Progresiva, Distancia (m), Este (m), Norte (m), Cota terreno (m), Tipo (V, E o T) |
| `puntos.csv` | Puntos limpios | Mismo formato de entrada: se reimporta igual |
| `puntos_sobre_eje.xlsx` | Proyección | Progresiva, distancia y lado I/D |
| `linea.kml` | Google Earth | Eje, estructuras y predios |
| `perfil_redlin.tpg` | Perfil para REDLIN | Formato 2 del manual de REDLIN; deflexión + izquierda |
| proyecto `.sel` | Todo el trabajo | JSON; ida y vuelta sin pérdida, también entre Python y Rust |

## Normativa peruana aplicable

TopoCraft usa pocos valores normativos; el único que entra hoy en un cálculo es el ancho de la faja de servidumbre. La regla del repositorio se mantiene: ningún valor normativo sin fuente; lo que no la tiene se marca `PENDIENTE` o `EJEMPLO` y la app avisa.

| Norma | Qué aporta a TopoCraft | Cómo se usa |
| --- | --- | --- |
| [Código Nacional de Electricidad (Suministro 2011)](https://cdn.www.gob.pe/uploads/document/file/95751/RM_214_2011_DM.pdf), MINEM | Regla 011: uso obligatorio en todo el Perú, fiscaliza OSINERGMIN. Parte 2, líneas aéreas: Sección 23 Distancias de seguridad (p. 116), Sección 25 Cargas (p. 213), Sección 26 Resistencia (p. 224) | Marco general. TopoCraft no calcula despejes: entrega el perfil para que LineCraft los verifique |
| CNE Suministro 2011, Regla 219.B.2 y Tabla 219 | Faja de servidumbre de 11 m para 20 a 36 kV; si el desplazamiento por viento da más, el mayor (219.B.4) | Valor por defecto de `ancho_servidumbre_m` en catastro, con su fuente. Verificado en el repositorio con los PDF del autor; no se releyó al escribir esta especificación |
| CNE Suministro 2011, Regla 232 | Distancia vertical mínima del conductor al terreno, según superficie y cruce | Dato de proyecto en LineCraft. TopoCraft solo marca en el perfil los cruces (vías, ríos) que el usuario registre |
| Normas DGE/MINEM de electrificación rural (DGE 018-2003, RD 023-2003, RD 024-2003, DGE/MEM-DEP 501) | Diseño de líneas y redes, armados, conductores | Las usan LineCraft y GridCraft; ya citadas en `docs/` |

**Reglas para agentes**

- Un valor normativo nuevo va en un CSV de `data/` cuya primera línea es `# fuente: <norma, tabla, página>`.
- Sin fuente verificable, el archivo se llama `*_PENDIENTE_REVISION.csv` y el código avisa al usarlo.
- El relieve SRTM o de DEM ráster nunca se presenta como levantamiento: plano y perfil llevan el rótulo REFERENCIAL.
- No se copian tablas de software comercial.

Queda abierto qué norma peruana fija la precisión o el procedimiento del levantamiento topográfico para líneas de electrificación rural; no se encontró en fuentes públicas y no se supone ninguna.

## Arquitectura y visor CADCraft

Todo el cálculo vive en el crate Rust `suite_motor` (`motor/src/`), sin dependencias de interfaz; la app egui y el servidor MCP solo llaman a sus funciones. El visor DXF es un programa aparte que abre los archivos ya escritos: no hay enlace en vivo.

```text
 Archivos de entrada            suite_motor (Rust)                 Salidas
 CSV/TXT, DXF, KML, GPX  --->   entrada.rs, utm.rs        --->     plano.dxf, perfil.dxf
 RLT, TPG, .hgt                 tin.rs, geo.rs, catastro.rs        perfil.pdf, perfil.xlsx
                                dxf.rs, pdf.rs, salidas.rs         puntos.csv, linea.kml, .tpg
                                documento.rs (proyecto .sel)
                                     ^            ^
                                     |            |
                              app egui        servidor MCP
                           (app/otros.rs)     (app/mcp.rs)

 plano.dxf / perfil.dxf  --->  visor DXF externo (CADCraft u otro), sin retorno
```

El proyecto `.sel` es el único estado; importar, procesar y exportar lo leen y lo escriben.

**Capas y reglas**

- **Motor** (`motor/src/*.rs`): funciones puras que reciben datos y devuelven `Result<_, String>` con mensajes en español. Sin `egui`, sin diálogos, sin rutas fijas.
- **Documento** (`documento.rs`): guarda `ParamTopo` (equidistancia, curvas mayores cada N, paso del perfil), puntos, eje, catastro y ancho de servidumbre; `topografia()` devuelve puntos limpios, reporte, TIN, curvas y perfil.
- **App** (`app/otros.rs`, `panel_topo`): botones Importar puntos, Importar eje, Procesar (F5), Exportar, Editar puntos, Rutas y viviendas.
- **MCP** (`app/mcp.rs`): hoy sin herramientas de TopoCraft; el hito 2 las agrega con las mismas funciones del motor.
- **Python** (`suite_electrica/`): referencia congelada. No se edita; solo explica de dónde salen los casos de `motor/tests/*.txt`.
- **Crates aprobados**: `spade` (TIN), `calamine` y `rust_xlsxwriter` (Excel), `quick-xml` (KML, GPX), `printpdf` (PDF), `csv`, `serde`. Uno nuevo requiere el visto bueno de Renzo.

**Contrato con el visor DXF (CADCraft)**

1. TopoCraft escribe un DXF R12 ASCII completo en disco (unidades m, capas de la sección Formatos).
2. Si el usuario configuró la ruta del visor, la app lo lanza como proceso aparte con un solo argumento: la ruta absoluta del DXF. Si no, abre el archivo con la aplicación que Windows tenga asociada.
3. La ruta del visor se guarda en la configuración del usuario, no en el `.sel`.
4. Nada vuelve del visor a TopoCraft: lo que se edite allí no cambia el proyecto.

La versión Python ya hace esto (menú *Herramientas → Configurar visor DXF (CADCraft)*, prueba en `tests/test_gui.py`); la app Rust aún no tiene ese ajuste y es parte del hito 1. Qué programa es exactamente CADCraft no está confirmado: el README solo dice que «se usa solo como visor externo de DXF», y una búsqueda pública encontró proyectos distintos con ese nombre.

## Estructura propuesta del repositorio

Se mantiene la estructura actual de `suite-electrica` y solo se agregan archivos; nada se mueve ni se renombra. Lo marcado `(nuevo)` es propuesta y aún no existe.

```text
suite-electrica/
  AGENTS.md                      (nuevo) reglas para agentes: sección AGENTS.md de este documento
  README.md
  docs/
    topocraft.md                 fundamentos de cálculo (se amplía por hito)
    ESPEC_TOPOCRAFT.md           esta especificación
    COMPARACION_ESOLUTIONS.md    se actualiza al cerrar cada hito
  data/
    plantillas/
      codigos_campo.csv          (nuevo, hito 3) códigos de campo de EJEMPLO
  examples/
    topocraft/                   (nuevo) levantamiento sintético + eje + salidas esperadas
  motor/
    src/
      entrada.rs  utm.rs  tin.rs  geo.rs  catastro.rs  kml.rs
      dxf.rs  pdf.rs  salidas.rs  documento.rs
      raster.rs                  (nuevo, hito 3) GeoTIFF / DEM a puntos y curvas
      ortofoto.rs                (nuevo, hito 3) imagen georreferenciada de fondo
      codigos_campo.rs           (nuevo, hito 3) prefijos de campo a capas y lotes
      app/
        otros.rs                 panel TopoCraft (+ visor DXF, selección en planta)
        mcp.rs                   (+ herramientas topo_*)
        ajustes.rs               (nuevo, hito 1) ruta del visor DXF y otras preferencias
    tests/
      archivos/                  entradas válidas y problemáticas
      visor_dxf.rs               (nuevo, hito 1)
      topo_mcp.rs                (nuevo, hito 2)
      importar_varios.rs         (nuevo, hito 2)
      rutas_planta.rs            (nuevo, hito 2)
      raster.rs  ortofoto.rs  codigos_campo.rs  (nuevos, hito 3)
  suite_electrica/               Python congelado: no se edita
```

Nombres de archivos, funciones y mensajes en español, como el resto del repositorio.

## Hitos

Cuatro hitos llevan TopoCraft del estado actual a la par con TOPOMAGIC; cada uno se cierra solo cuando `cargo test --release` pasa y sus pruebas de aceptación están en verde. El orden sigue el criterio de `docs/COMPARACION_ESOLUTIONS.md`: primero lo que cambia resultados, luego lo que ahorra tiempo, al final la presentación. No tienen fechas: Renzo las fija.

1. **H1. Contrato y visor.** `AGENTS.md` en la raíz; `docs/ESPEC_TOPOCRAFT.md`; `examples/topocraft/` con salidas esperadas; ajuste del visor DXF en la app Rust (contrato de Arquitectura); rótulo REFERENCIAL en todo plano o perfil que venga de SRTM. *Cierra con*: A1 a A6, A12 y A13 en verde.
2. **H2. Agentes y rutas en planta.** Herramientas MCP `topo_importar`, `topo_procesar`, `topo_exportar`, `topo_eje` (invertir, cortar, unir); importar varios archivos de una vez; crear rutas y vértices con el ratón en planta; unir rutas en T al importar; seleccionar puntos en planta; medir. *Cierra con*: A7 a A9 en verde.
3. **H3. Fuentes de terreno y catastro.** Curvas desde DEM ráster GeoTIFF (EPSG:4326 a UTM, malla de 10 m, interpolación bilineal, siempre REFERENCIAL); polígonos KML como lotes; ortofoto georreferenciada como fondo (solo vista, no se exporta al DXF); códigos de campo con tabla de prefijos de EJEMPLO; leer `.top` si se descifra con la técnica de `docs/FORMATO_ESOLUTIONS.md`. *Cierra con*: A10 y A11 en verde.
4. **H4. Vías y láminas.** Vías (manual de TOPOMAGIC §6.5 a 6.7); lámina de perfil con guitarra; bloques del usuario (INSERT) en planos. *Cierra con*: pruebas que Renzo defina al iniciar el hito.

Fuera de estos hitos: descargar relieve de un geoservidor por internet. Requiere decidir antes si la app puede conectarse a la red.

## Pruebas de aceptación

Cada prueba es automática, vive en `motor/tests/` y falla si el comportamiento se rompe. A1 a A5 y A13 ya existen o se apoyan en pruebas que existen; las demás se escriben en su hito. Las tolerancias marcadas *(supuesto)* son propuestas y Renzo puede cambiarlas.

| ID | Qué se prueba | Criterio de aprobación | Dónde |
| --- | --- | --- | --- |
| A1 | Regresión completa | `cargo test --release` pasa, con `tin.txt`, `utm.txt` y `archivos_esperado.txt` sin cambios no explicados | todo `motor/tests/` |
| A2 | Perfil sobre el TIN | Cota del perfil frente a interpolación manual por 3 puntos: error < 1 cm (hoy ≈ 1e-10 m) | `tests/tin.rs` |
| A3 | Archivos problemáticos | Los 14 archivos de `tests/archivos/` dan el error o aviso esperado; ninguno provoca un fallo del programa | `tests/archivos.rs` |
| A4 | Grados en vez de metros | CSV con coordenadas geográficas da el error «parecen geográficas» | `tests/archivos.rs` |
| A5 | Ida y vuelta | `puntos.csv` exportado se reimporta igual; `.sel` guarda y abre sin pérdida; TPG se relee igual | `tests/kml.rs`, `tests/proyectos.rs`, `tests/exportar_tpg.rs` |
| A6 | Visor DXF | Con ruta configurada se lanza una vez `[visor, ruta absoluta del .dxf]`; sin ruta, la app del sistema; el `.sel` no cambia | `tests/visor_dxf.rs` (nuevo) |
| A7 | MCP de TopoCraft | Importar, procesar y exportar `examples/topocraft/` por MCP da los mismos DXF y CSV byte a byte, y las mismas celdas Excel, que la app | `tests/topo_mcp.rs` (nuevo) |
| A8 | Varios archivos | CSV + KML juntos = unión de puntos, con los duplicados reportados una sola vez | `tests/importar_varios.rs` (nuevo) |
| A9 | Rutas en planta | Eje creado con N clics: longitud = suma de lados ± 1 mm; unir en T conserva vértices y progresivas | `tests/rutas_planta.rs` (nuevo) |
| A10 | DEM ráster | Plano inclinado sintético en GeoTIFF: cotas del perfil a ≤ 0,05 m de la función *(supuesto)*; plano y perfil rotulados REFERENCIAL | `tests/raster.rs` (nuevo) |
| A11 | Códigos de campo | Cada prefijo de la tabla va a su capa; un prefijo desconocido da aviso, no error | `tests/codigos_campo.rs` (nuevo) |
| A12 | Rótulo REFERENCIAL | Todo DXF y PDF hecho con puntos SRTM lleva el texto REFERENCIAL en la lámina | `tests/srtm.rs` |
| A13 | Rendimiento | 37 627 puntos SRTM: limpiar, TIN y curvas en ≤ 1 s cada uno en la HP Victus *(supuesto; hoy 0,2 / 0,06 / 0,3 s)* | prueba manual con registro en `docs/PLAN_RUST.md` |

Una prueba que cambie un resultado de referencia se acepta solo si el mismo commit actualiza el archivo esperado y explica el motivo.

## AGENTS.md para agentes de código

Texto listo para copiar a `AGENTS.md` en la raíz del repositorio; Codex lo lee con ese nombre, y para Claude Code y Gemini CLI se puede copiar igual a `CLAUDE.md` y `GEMINI.md`.

```markdown
# AGENTS.md — Suite Eléctrica

Suite libre (MIT) para ingeniería eléctrica de distribución en Perú. Módulos: TopoCraft,
LineCraft, GridCraft, PresuCraft. Idioma del código, mensajes, commits y docs: español.

## Dónde trabajar
- Cálculo: `motor/src/*.rs` (crate `suite_motor`, sin dependencias de interfaz).
- Interfaz egui: `motor/src/app/`. Servidor MCP: `motor/src/app/mcp.rs`.
- `suite_electrica/` (Python) es referencia CONGELADA: no la edites.
- Especificación de TopoCraft: `docs/ESPEC_TOPOCRAFT.md`. Fórmulas: `docs/topocraft.md`.

## Antes de cambiar algo
1. `git pull`.
2. Lee la especificación y el `.rs` que vas a tocar.
3. Trabaja en una rama; un hito o una función por rama.

## Compilar y probar (Windows 11, toolchain GNU)
$env:Path = "$env:USERPROFILE\.cargo\bin;C:\mingw64\bin;" + $env:Path
cd motor
cargo test --release
cargo build --release --bin suite-electrica

## Reglas que no se rompen
- `cargo test --release` pasa antes de cada commit.
- Cada función nueva deja una prueba en `motor/tests/` que falla sin el cambio.
- No cambies fórmulas de `docs/topocraft.md` sin actualizar el documento y la prueba.
- Si un cambio altera un archivo de referencia (`motor/tests/*.txt`), actualízalo en el
  mismo commit y explica el motivo en el mensaje.
- Ningún valor normativo sin fuente. Va en `data/` con `# fuente: <norma, tabla, página>`
  en la primera línea. Sin fuente: `*_PENDIENTE_REVISION.csv` y aviso en la app.
  Nunca inventes un valor del CNE ni de normas DGE.
- Relieve de SRTM o DEM ráster = REFERENCIAL en planos y perfiles.
- Coordenadas: UTM WGS84 zonas 17S, 18S, 19S, en metros. Grados solo en KML y GPX.
- Errores: `Result<_, String>` con mensaje en español para el usuario. Nunca `unwrap()`
  sobre datos de un archivo; un archivo malo da error o aviso, no un cierre.
- Crates nuevos: solo con visto bueno de Renzo. Aprobados: spade, calamine,
  rust_xlsxwriter, quick-xml, printpdf, csv, serde, eframe/egui, egui_plot, rfd.
- DXF de salida: R12 ASCII con el escritor propio (`dxf.rs`).
- El visor DXF (CADCraft u otro) es externo: se lanza con la ruta del .dxf; nada vuelve.

## Lo que nunca se hace
- Copiar código, tablas, bloques o datos de TOPOMAGIC, REDLIN, REDCAD o PRESIO.
- Tocar sus ejecutables, licencias o activación. Sus reportes solo se usan en local para
  comparar y no se suben al repositorio.
- Subir datos personales, levantamientos de clientes o credenciales.
- Hacer push a `main`, publicar releases o borrar etiquetas sin pedirlo Renzo.

## Al terminar
- Marca el avance en `docs/COMPARACION_ESOLUTIONS.md` y en el README (hoja de ruta).
- Commits cortos en español. PR en borrador con: qué cambia, prueba que lo cubre,
  y cualquier valor marcado PENDIENTE.
```

## Supuestos y preguntas abiertas

**Supuestos**

- El motor es Rust, confirmado por Renzo el 10/12/2026. El acuerdo inicial fue Python, pero `docs/PLAN_RUST.md` registra el 13/11/2026 la decisión de reescribir todo en Rust, y el ejecutable publicado ya es Rust.
- CADCraft es un visor DXF externo que acepta la ruta del archivo como argumento, como lo usa la versión Python.
- Las tolerancias de A10 y A13 son propuestas.
- Funciones de TOPOMAGIC tomadas de la comparación del repositorio con su manual, no de una fuente pública del fabricante.
- Ancho de faja de 11 m (Regla 219, 20 a 36 kV) tomado de lo que el repositorio verificó; no se releyó en el CNE al escribir esta especificación.

**Preguntas abiertas**

- [x] Motor para lo que falta: Rust (confirmado el 10/12/2026).
- [ ] ¿Qué programa es CADCraft (nombre, sitio, versión) y acepta abrir un archivo por línea de comandos?
- [ ] ¿Qué norma o términos de referencia fijan la precisión del levantamiento para líneas rurales?
- [ ] ¿La app puede descargar relieve por internet, o todo queda local?
- [ ] ¿H4 (vías y láminas) entra en este semestre o después?

## Fuentes

- [Repositorio suite-electrica](https://github.com/gaelrenzo/suite-electrica): README, `docs/topocraft.md`, `docs/COMPARACION_ESOLUTIONS.md`, `docs/FORMATO_ESOLUTIONS.md`, `docs/PLAN_RUST.md`, `docs/FUNCIONES_USADAS_EN_PROYECTOS.md`, `data/README.md` y código en `motor/src/`, leídos el 10/12/2026 (commit del 07/12/2026).
- [Código Nacional de Electricidad (Suministro 2011)](https://cdn.www.gob.pe/uploads/document/file/95751/RM_214_2011_DM.pdf), Ministerio de Energía y Minas: índice y Reglas 010 y 011 leídos; las Secciones 21 a 23 no se pudieron leer en esa copia.
