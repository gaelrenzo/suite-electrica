# Suite Eléctrica frente a ESOLUTIONS: comparación para mejorar

Comparación función por función con REDLIN 2023, REDCAD 2023, PRESIO 2023 y TOPOMAGIC 2020
(lo usado en proyectos reales y lo que falta portar: `FUNCIONES_USADAS_EN_PROYECTOS.md`),
tomada de sus manuales de usuario (índices y capítulos citados) y de las validaciones numéricas
hechas con sus ejemplos (detalle en `PLAN_RUST.md`). Estado al 17/11/2026, versión `v0.2.4`.

**Leyenda:** ✅ igual y validado con el programa · ✔ la suite lo tiene (sin comparar o sin
equivalente) · ◐ parcial · ✗ falta.

## 1. Resumen

| Programa | Cálculo | Funciones | Lo que más falta |
|---|---|---|---|
| REDLIN | ✅ mismas cifras (catenaria, flechado, creep, cargas, postes, biposte H, terminal a media línea) | ◐ | Plantilla de planos con bloques; esquemas de aislamiento; terminales de derivación (TS) |
| REDCAD | ✅ caída de tensión BT, metrado, materiales | ◐ | Autodistribución BT desde lotes, capas, catastro como geodata, plantillas DXF |
| PRESIO | ✅ APU, fórmula polinómica, transporte | ◐ | Base de precios por región y desagregado de gastos generales |
| TOPOMAGIC | sin comparar (validado contra la versión Python) | ◐ | Ortofotos, vías, códigos de campo |

## 2. REDLIN (líneas primarias)

| Función (manual) | REDLIN | Suite | Nota |
|---|---|---|---|
| Importar topografía y rutas (§4.2) | sí | ✔ | CSV, DXF, KML, GPX, Excel RLT, SRTM |
| Exportar topografía a Excel (§4.3) | sí | ✔ | perfil.xlsx |
| Criterios de diseño (§4.4) | panel | ✔ | parámetros del proyecto con fuente |
| Diseño en vista perfil y planta (§4.6–4.7) | sí | ✔ | arrastrar, agregar y eliminar en ambas vistas |
| Cálculo mecánico del conductor (§9.2) | sí | ✅ | catenaria/parábola, cambio de estado, creep |
| Tiro vs. temperatura / tabla de flechado | sí | ✅ | |
| Cargas y momentos de postes, FS | sí | ✅ | con retenida en ángulo, anclaje, biposte H, terminal a media línea |
| Terminal de derivación (TS) | sí | ◐ | difiere: falta el ángulo de la derivación (ver PLAN, punto 3) |
| Alerta despeje al terreno, vista semáforo (fig. 27) | sí | ✔ | alerta DMS y colores en el perfil |
| Alerta separación horizontal a medio vano (fig. 29) | sí | ✔ | alerta H |
| Alerta fuerzas longitudinales (fig. 31) | sí | ✔ | FS poste (L) |
| Alerta fuerzas verticales positivas (fig. 33) | sí | ✔ | S↑ con aislador rígido o en suspensión; exceso como % del vano peso máximo del armado |
| Alerta rotura de espiga (fig. 35) | sí | ✔ | carga máx. por espiga |
| Alerta rotura de cruceta (fig. 37) | sí | ✔ | Cr: fuerza por fase en T, F y V contra la carga de trabajo de la cruceta; V de las crucetas de madera DGE por DGE 018 §5.3 |
| Alerta de vano peso (fig. 39) | sí | ✔ | P↓: contra `vano_peso_max_m` del armado |
| Vibraciones eólicas y amortiguadores (§9.5, fig. 41) | CIGRE TB 273 | ✔ | alerta H/w y L·D/m; amortiguadores por tabla del fabricante |
| Esquemas de aislamiento y ensambles (fig. 25) | sí | ✗ | proyección de ensambles-aislador y oscilación de cadenas |
| Distancias de seguridad a cruces | sí | ✔ | tabla de cruces con fuente del CNE |
| Base de datos editable, export/import (§7) | sí | ◐ | catálogos editables en la app; sin importar/exportar la base completa |
| Plantilla de planos con bloques (§8) | sí | ◐ | `plantilla_lamina.dxf` junto al proyecto (marco, cajetín, logos en mm de papel; campos {PROYECTO} {PLANO} {LAMINA} {ESCALA} {FECHA}…); sin insertar BLOCK del usuario |
| Reportes de planos y planillas (§10.2–10.3) | sí | ✔ | perfil DXF con lámina, planilla Excel, memoria PDF |
| Reportes de todas las derivaciones (§10.4) | sí | ◐ | una línea por proyecto |
| Teclas rápidas (§11.1) | sí | ◐ | Ctrl+N/O/S/Z, F6, Supr |

## 3. REDCAD (redes primarias y secundarias)

| Función (manual) | REDCAD | Suite | Nota |
|---|---|---|---|
| Cargar plano catastral DXF (§4.2) | sí | ✔ | fondo DXF en GridCraft; catastro de predios en TopoCraft |
| Catastro como geodata (lotes seleccionables) | sí | ✗ | base del autodiseño de REDCAD |
| Parámetros de la localidad (§4.4) | sí | ✔ | parámetros de la red con fuente |
| Diseño de media tensión (§4.5) | sí | ✔ | red primaria 22,9 kV (sin equivalente de caída MT en REDCAD) |
| Diseño de baja tensión (§4.6) | sí | ✔ | editor en planta |
| Caída de tensión, vista semáforo (§4.7) | sí | ✅ | 106 tramos, ≤ 0,06 % |
| Selección, mover, deshacer/rehacer (§5) | sí | ✔ | Mayús+clic, Ctrl+Z, Ctrl+Y |
| Autodistribución de estructuras BT desde lotes (§6.1.3) | sí | ◐ | desde el catastro o un DXF de lotes; no sigue calles (hay que mover postes) |
| Autodistribución de suministros BT (§6.1.4) | sí | ◐ | asignación múltiple manual; sin regla automática por normativa |
| Autodiseño de suministros MT (§6.1.5) | sí | ✗ | armados MT por regla de la base de datos |
| Autodiseño de conductores | no | ✔ | exclusivo de la suite |
| Robot supervisor del diseño (fig. 28) | sí | ✔ | revisión automática (hoja «Revisión») |
| Capas (§6.5) | sí | ✔ | menú «Capas»: fondo DXF, topografía, vanos, nombres, retenidas, alumbrado, SED y tipo de poste |
| Metrado y materiales | sí | ✅ | 33/33 renglones; 18/22 materiales de cantidad fija |
| Plantilla DXF personalizada y bloques (§8) | sí | ◐ | `plantilla_lamina.dxf` junto al proyecto (marco, cajetín, logos en mm de papel; campos {PROYECTO} {PLANO} {LAMINA} {ESCALA} {FECHA}…); sin insertar BLOCK del usuario |
| Reportes de varias redes (§9.4) | sí | ◐ | metrado sumado en PresuCraft; sin planillas combinadas |
| Importar base de datos a varias redes (§7.5) | sí | ✗ | |

## 4. PRESIO (presupuesto)

| Función | PRESIO | Suite | Nota |
|---|---|---|---|
| Presupuesto por unidades constructivas | sí | ✅ | |
| Análisis de precios unitarios | sí | ✅ | 102/102 partidas |
| Fórmula polinómica | sí | ✅ | 3/3 fórmulas |
| Transporte por origen (hoja «Flete T») | sí | ✅ | 164/172 renglones iguales, resto ≤ 0,005 S/ |
| Metrado desde REDLIN/REDCAD | sí | ✔ | desde LineCraft y GridCraft (varias redes) |
| **Base de precios por región** | sí | ✗ | la suite trae precios de EJEMPLO |
| Desagregado de gastos generales | sí | ✗ | la suite usa un porcentaje |
| Cronograma | — | ✗ | |

## 5. TOPOMAGIC (topografía)

| Función (manual) | TOPOMAGIC | Suite | Nota |
|---|---|---|---|
| Importar topografía (§4.1–4.3) | sí | ✔ | sin importación masiva de varios archivos |
| **Importar ortofotos (§4.4)** | sí | ✗ | fondo georreferenciado |
| Exportar topografía (§4.5) | sí | ✔ | plano DXF y `puntos.csv` (se reimporta igual) |
| Selección de puntos y objetos (§5.1–5.3) | sí | ◐ | tabla de puntos; sin selección en el plano |
| Insertar puntos manualmente (§6.2) | sí | ◐ | en la tabla, no en el plano |
| Crear rutas y vértices (§6.3–6.4) | sí | ✗ | el eje se importa |
| **Vías (§6.5–6.7)** | sí | ✗ | |
| Medición (§6.8) | sí | ◐ | herramienta «Medir» en el plano de GridCraft (se engancha a los postes) |
| Catastro (§7.1) | sí | ✔ | predios afectados por la faja |
| Curvas de nivel (§7.3) | sí | ✔ | |
| Numeración y validación de viviendas (§7.4–7.5) | sí | ✔ | «Rutas y viviendas ▾»: por progresiva o por filas; sin nombre, repetidas, degeneradas, superpuestas |
| Traslación, rotación, elevación (§7.7–7.9) | sí | ✔ | editor de puntos |
| Proyectar puntos sobre ruta (§7.11) | sí | ✔ | `puntos_sobre_eje.xlsx` al exportar: progresiva, distancia y lado I/D |
| Unir, separar, empalmar rutas (§7.12–7.15) | sí | ✔ | conserva estructuras hasta el corte/empalme |
| Invertir ruta (§7.14) | sí | ✔ | conserva estructuras y cruces |
| Perfil desde geoservidor (§7.16) | sí | ◐ | SRTM desde archivo `.hgt`, sin descarga |
| Perfil desde curvas de nivel (§7.17) | sí | ✔ | «Importar puntos» de un DXF de curvas (polilíneas con elevación); prueba `tests/curvas_perfil.rs` |
| Ver en Planeta (§7.18) | sí | ✔ | `linea.kml` (eje, estructuras, predios) y `red.kml` para Google Earth |
| Códigos de campo y CTU (§8–9) | sí | ✗ | levantamiento de lotes con prefijos |

## 6. Mejoras priorizadas

Criterio: primero lo que cambia resultados o la seguridad del diseño; después lo que más tiempo
ahorra en un proyecto como el LP Capachica–Llachón; al final la comodidad.

### Prioridad 1: verificaciones que faltan (seguridad del diseño)
1. ✅ Arrancamiento, rotura de cruceta y vano peso máximo (18/11; prueba `tests/alertas_armado.rs`).
   Los límites de cruceta (T-F-V) y vano peso van en el catálogo de armados con su fuente.
4. **Terminales de derivación (TS)**: pedir el ángulo de la derivación y combinar las cargas
   (ya existe `derivaciones.rs`); validar con REDLIN mientras dure la demo.

### Prioridad 2: lo que más tiempo ahorra
5. ◐ **Autodistribución de estructuras BT desde lotes** (18/11; `red::autodistribuir`, prueba
   `tests/red_autodistribucion.rs`, revisado en pantalla). Falta: seguir el trazo de las calles.
6. ✅ **Numeración y validación de viviendas** (18/11; `tests/rutas_viviendas.rs`, revisado en pantalla).
7. ✅ **Exportar KML** y **puntos a CSV** (18/11; `motor/src/kml.rs`, prueba `tests/kml.rs`).
8. ✅ **Capas** en GridCraft (18/11; revisado en pantalla).
9. ✅ **Unir, separar y empalmar rutas**; proyectar puntos sobre la ruta (18/11; revisado en pantalla).

### Prioridad 3: entrega y presentación
10. ◐ **Plantilla de planos** del usuario (18/11; `dxf::aplicar_lamina`, prueba `tests/plantilla_lamina.rs`).
    Falta: insertar bloques (BLOCK/INSERT) del usuario en postes y retenidas.
11. **Esquemas de aislamiento**: ensambles por armado y oscilación de cadenas de suspensión.
12. **Base de precios por región** y desagregado de gastos generales en PresuCraft.
13. **Ortofotos** como fondo georreferenciado.
14. Planillas combinadas de varias redes y de todas las derivaciones.

### Ya no hace falta perseguir
- Autodiseño de conductores y caída de tensión en MT: REDCAD no los tiene; la suite los valida
  con cálculo a mano y con la fórmula de la DGE/MEM-DEP 501.
- Robot supervisor: cubierto por la revisión automática del diseño.

## Comparación en pantalla REDLIN 2023 ↔ LineCraft (18/11)

Ruta 10 «Minas de Hualapampa 2» del ejemplo `SER-ejemplo.len` (2 791,53 m, 9 estructuras, AAAC 50,
monofásico), cargada en ambos programas manejando sus interfaces. De REDLIN se exportaron la topografía
(RLT ACUMULADA/ANGULO), la configuración, los suministros y la planilla de estructuras.

| Qué | Resultado |
|---|---|
| Perfil importado | igual: 2 791,53 m y las mismas cotas de terreno en las 9 estructuras |
| Tiro en máximo esfuerzo, estado inicial (vano 446,89 m) | 480,57 vs 479,16 kgf (+0,3 %) |
| Parámetro en máximo esfuerzo, final con creep, vano largo (446,89 m) | 1 773 vs 1 762 m (+0,6 %) |
| Ídem, vanos cortos (140-240 m) | +3 % a +7 % (la suite más tensa) |
| Comparador sobre los 256 vanos del ejemplo | mediana 0,58 % (vanos solos), p90 8,4 %: diferencia abierta en vanos cortos |

Corregido a partir de esta prueba:
- **Importar perfil (RLT/TPG)** en TopoCraft: el perfil de REDLIN/TOPOMAGIC (RLT ACUMULADA/ANGULO con
  selector de ruta, o `.tpg`) ya no exige nube de puntos; usa las coordenadas reales de los vértices
  si el RLT las trae. Antes «Importar puntos» con ese RLT daba un error de programador.
- **Estructuras en progresivas…** (pegar `progresiva;tipo;armado`) y progresiva editable en la planilla:
  antes solo se podían mover arrastrando.
- **Curvas σ(ε) inicial y de creep** del conductor en la interfaz, y aviso si la condición final es
  «creep» sin curva: antes el creep no se aplicaba en silencio (flechas finales ~6 % menores en el
  ejemplo, despejes optimistas).

- **EDS por tramo**: columna «EDS tramo (%)» en la planilla (y 4.º campo en «Estructuras en
  progresivas…», `eds_pct` en el CSV): fija el templado del tramo de tensado que empieza en esa
  estructura, como el templado por vano de REDLIN (14 % en los vanos de 864,5 y 715,11 m del ejemplo).
  Vacío = EDS del proyecto. Llega a cálculo mecánico, flechado y guardado (prueba `eds_por_tramo`).

Diferencias de función que siguen:
- **EDS por vano dentro de un tramo**: REDLIN puede fijarlo vano a vano; la suite lo fija por tramo de
  tensado (entre anclajes). Para un vano largo aislado basta con anclar sus extremos.
- **Vano flojo** en la salida de una derivación (REDLIN no tensa el primer vano de 10,61 m).
- Estado final con creep en vanos cortos: +3 a +8 % de tensión frente a REDLIN (causa no aislada).
- Al abrir la app sin plantilla, el proyecto vacío trae tiro máximo 40 % y zona 19S (la plantilla
  dice 60 %); hay que partir de «Nuevo proyecto».
