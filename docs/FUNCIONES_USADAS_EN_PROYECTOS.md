# Funciones de ESOLUTIONS usadas en proyectos reales y su estado en la suite

Inventario hecho al cerrar dos proyectos de curso (02/12/2026), hechos con TOPOMAGIC, REDLIN, REDCAD y
PRESIO y luego rehechos con la suite y scripts propios:

- **P1**: línea primaria rural 22,9 kV (perfil, cálculo mecánico, planos de perfil y planta, expediente).
- **P2**: red primaria y secundaria rural (43 viviendas, SED 100 kVA, 4 circuitos BT, alumbrado público),
  colocada desde un KML de rutas y viviendas; escenarios año 0 y año 20 siempre separados.

Lo que la suite no hacía se resolvió con scripts de Python del proyecto; esta lista dice qué ya se portó
y qué falta portar. Comparación general función por función: `COMPARACION_ESOLUTIONS.md`.

**Leyenda:** ✅ portado y probado · ◐ parcial · ✗ falta (se hizo con script o a mano).

## 1. TOPOMAGIC

| Usado en | Función / salida del programa | Suite | Qué falta |
|---|---|---|---|
| P1, P2 | Importar puntos (CSV PENZD, KML, Excel UTM) | ✅ | — |
| P1 | Perfil de la ruta (`.top`) y exportación para REDLIN | ✅ | se exporta `.tpg` y RLT ACUMULADA/ANGULO (`kml::escribir_tpg`, `tests/exportar_tpg.rs`) |
| P1 | Curvas de nivel y planta con curvas | ✅ | — |
| P2 | Curvas de nivel desde un DEM ráster (GeoTIFF 30 m, EPSG:4326) sobre la planta UTM | ✗ | script: malla UTM de 10 m, interpolación bilineal, `contourpy`; curva c/5 m y maestra c/25 m rotulada; se marcan REFERENCIALES (no es levantamiento) |
| P2 | Catastro de viviendas (polígonos del KML → centroides) | ◐ | `leer_kml` lee puntos y rutas; falta leer polígonos de viviendas como lotes |
| P2 | Rutas eléctricas dibujadas (varias polilíneas) | ◐ | se leen; falta unirlas en T automáticamente al importar (hoy lo hace `distribuir_en_rutas`) |
| P2 | Censo de abonados numerado | ✅ | numeración y validación de viviendas |

## 2. REDLIN (P1)

| Función / salida del programa | Suite | Qué falta |
|---|---|---|
| Diseño en perfil y planta, distribución de estructuras | ✅ | — |
| Cálculo mecánico, cambio de estado, creep (`CalculoMecanicoEst`) | ✅ | diferencia abierta +3 a +8 % en vanos cortos con creep |
| Tabla de flechado (`TablaFlechado`) | ✅ | — |
| Planilla de estructuras (`PlanillaEstTotal`) | ✅ | — |
| Cargas en postes, retenidas, FS, biposte | ✅ | terminal de derivación (TS) sin ángulo de derivación |
| Plano de perfil con guitarra y planta (`DistribucionVistaPerfil.dxf`) | ◐ | la lámina con guitarra, franja de planta, cuadro por poste y rótulo profesional se hizo con script; falta en la suite |
| Simbología de planos aprobados (poste, retenida, PAT, NM, SED biposte) | ◐ | documentada en `FORMATO_PLANOS_LP.md`; falta insertar esos bloques al exportar |
| Lámina de armados (detalles DGE) | ✗ | hecha con script |
| Esquemas de aislamiento | ✗ | — |

## 3. REDCAD (P2)

| Función / salida del programa | Suite | Qué falta |
|---|---|---|
| Red MT y BT en planta, caída de tensión (`CaidaTension`) | ✅ | — |
| Verificación normativa de caída BT (método DGE: ΔV % = 100·K·I·L/380 con factores K por conductor, límite 7 %) | ✗ | script; además peor fase contra 7,5 % NTCSER y MT contra 6 % |
| Solo conductores normalizados (CAAI ≤ 3x35) y división del circuito que excede el límite | ✗ | script: el extremo pasa a un circuito nuevo desde la SED, con su cable en doble circuito sobre los postes del original; aserciones de cumplimiento en ambos escenarios |
| Contraste con REDCAD (exportar la red propia para cargarla en el programa) | ✗ | script local; se compara circuito a circuito (diferencias ≤ 0,3 puntos donde la topología coincide) |
| Autodistribución de postes BT | ✅ | `red::distribuir_en_rutas` sigue las rutas (`tests/red_rutas.rs`); falta botón en la interfaz y lectura directa del KML |
| Red compartida MT/BT (postes de la MT en el tramo común) | ✗ | hecho con script |
| Circuitos por salida de la SED | ✗ | hecho con script (por dirección de la ruta) |
| Balance de fases (`BalanceBT`) | ✗ | asignación de monofásicos por momento eléctrico y caída fase-neutro con neutro fasorial: script |
| Conductor por tramo según usuarios aguas abajo | ◐ | `autodisenar` elige por caída; falta regla por número de usuarios (troncal/ramal) |
| Escenarios año 0 y año 20 separados | ◐ | se corre la red dos veces; falta escenario en el proyecto. Proyección por circuito con redondeo cuya suma debe igualar el total (aserción) |
| Armados RD 023 por topología (E1–E6), retenidas y PAT | ✗ | regla por ángulo, extremo, derivación y cambio de sección: script |
| Alumbrado público por norma (reparto por circuito, prioridad vías) | ✗ | script: PI = KALP·NU/(NHMAP·PPL) al entero inferior (Norma DGE AP rural), ubicación por poste con prioridad y separación mínima; las luminarias se ubican antes de dividir circuitos para no moverlas |
| Planilla de red secundaria (`PlanillaRS`) | ◐ | tablas en `caida_tension.xlsx`; falta la planilla por poste (armado, retenida, PAT, acometidas, luminaria) |
| Metrado (`MetradoRS`) | ✅ | — |
| Abrir el proyecto `.red` cuando vence la licencia | ◐ | red BT por SED con coordenadas, conductores (R, K) y cargas ✅, contrastado con `CaidaTension.xls` (`FORMATO_ESOLUTIONS.md`); faltan armados, sistema y parámetros |
| Plano de redes (`PlanoRedPrimariaMT/SecundariaBT.dxf`) | ◐ | planta A1 con cuadro por poste, cuadro de cargas y metrado: script |
| Diagrama unifilar | ✗ | script; número de circuitos leído de los resultados |
| Cuadro de cargas como lámina (cargas, balance de fases, ΔV y luminarias por escenario) | ✗ | script (lámina A3 CC-01) |

## 4. PRESIO (P1, P2)

| Función / salida del programa | Suite | Qué falta |
|---|---|---|
| Presupuesto, APU, fórmula polinómica, flete | ✅ | — |
| Metrado desde la red / la línea | ✅ | — |
| Base de precios por región | ✗ | — |

## 5. Fuera de ESOLUTIONS (se necesitó para entregar)

| Necesidad | Suite | Qué falta |
|---|---|---|
| Memoria de cálculo y resumen en PDF | ◐ | la suite da memoria PDF de la línea; la de la red se hizo en LaTeX con script |
| Expediente compilado (volúmenes, láminas insertadas) | ✗ | script: un solo Markdown generado con los resultados → pandoc → LaTeX (lualatex); del mismo Markdown sale la memoria descriptiva en `.md` y PDF; láminas y detalles DGE con `pdfpages`; lo no validado se escribe como NO VALIDADO / DATO REQUERIDO |
| Exportar DWG | ✗ | se usa ODA File Converter externo |
| KML del diseño para Google Earth | ✅ | `linea.kml` y `red.kml` |

## 6. Lecciones de P2 (02/12/2026)

- Un número fijo en un documento se desactualiza: memoria, expediente, cuadro de cargas y láminas se regeneran
  desde un único `resultados.json`; una búsqueda final verifica que no queden valores viejos.
- Los límites normativos van con su fuente; si la fuente no está verificada, se informa así en el documento.
- El modelo de REDCAD queda desactualizado cuando cambia la topología (y la licencia de prueba vence): sirve de
  contraste, no de resultado final. Por eso conviene que la suite haga la verificación DGE por sí misma.

## 7. Orden propuesto para portar

1. **Red BT completa desde KML** (P2): leer polígonos de viviendas, `distribuir_en_rutas` en la interfaz,
   circuitos por salida de la SED, regla de conductor por usuarios, escenarios 0/20 años.
2. **Fases y caída fase-neutro** con neutro fasorial, y **verificación DGE** (K·I·L, 7 %) con división
   automática de circuitos y solo conductores normalizados.
3. **Armados RD 023 automáticos** con retenidas y PAT, y **alumbrado público** por norma.
4. **Láminas**: planta con cuadro por poste y simbología aprobada (bloques), perfil con guitarra,
   unifilar y lámina de armados.
5. Expediente desde resultados (Markdown → LaTeX) y curvas de nivel desde DEM ráster.
6. Red compartida MT/BT, terminal de derivación (TS), esquemas de aislamiento, precios por región.

Cada punto entra con una prueba que falle sin el cambio y se marca ✅ aquí.
