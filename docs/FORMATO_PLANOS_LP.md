# Formato de planos de línea primaria (simbología y láminas)

Especificación de las láminas de entrega de una línea primaria MT tal como se piden en expedientes
peruanos, para que LineCraft/TopoCraft las generen. Se tomó de:

- **Norma DGE «Símbolos gráficos en electricidad», Sección 9** (MINEM; RM 091-2002-EM/VME):
  09-91-03 línea aérea (trazo continuo), 09-91-18 retenida inclinada, 09-91-19 retenida vertical,
  09-91-20 soporte de concreto (círculo), 09-91-21 madera, 09-91-22 metálico, 09-90-12 SED monoposte.
- **Plano de línea primaria 22,9 kV de un proyecto de curso revisado (EPIME – UNA Puno)**: bloques
  POSTE, RETENIDA, PAT-1, CUADRO_POSTE y NM, su leyenda y su leyenda de estructuras. La geometría de
  abajo se midió en ese DWG (unidades del bloque).
- **Estructura** (no contenido) de la plantilla de rótulo de perfil de REDLIN: campos del cajetín y
  banda de datos bajo el perfil. No se copia ningún bloque ni marca de software comercial.

Estado en la suite: hoy se exporta un perfil DXF en una sola lámina con cajetín simple y una planta
general; lo de este documento lo produce un script de referencia del proyecto de ejemplo (Python +
ezdxf, PDF y DXF/DWG). Lo pendiente está en [Por implementar](#por-implementar).

## Juego de láminas

| Código | Formato | Escala | Contenido |
|---|---|---|---|
| PG-01 | A1 | 1:20 000 | Planta general: cuadrícula UTM 1 km, N.M., trazo, estructuras con símbolo, vértices, cruces, curvas de nivel; cuadros de coordenadas de vértices, leyenda de estructuras, datos técnicos, leyenda y relación de láminas |
| PL-01…n | A3 | 1:5 000 | Planta por tramos con **cuadro por poste**, vanos rotulados, retenidas orientadas, PAT, cruces, vértices, «viene de / continúa en», leyenda y clave de láminas |
| PP-01…n | A3 | H 1:5 000, V 1:500 (1:1 000 si el desnivel no cabe) | Perfil longitudinal + franja de planta (eje rectificado) + guitarra |
| UN-01 | A3 | S/E | Diagrama unifilar y datos eléctricos |

Cortes: las PP avanzan por progresiva (≈ 1 750 m por hoja a 1:5 000 en A3); las PL se cortan cuando
el tramo deja de caber en la ventana (1 460 × 1 110 m a 1:5 000, con 130 m de margen).

## Simbología

| Elemento | Símbolo | Geometría (unidades del bloque; poste en el origen) | Color / capa |
|---|---|---|---|
| Poste de concreto (CAC) | Círculo vacío, **igual para todo tipo de estructura**: el tipo lo da el armado | círculo r = 2,5 | rojo · `RP_POSTE` |
| Retenida simple (RS) | Línea con arco en el extremo | línea de 3,6 a 8,8 desde el poste; arco r = 1,78 con centro a 7,02, abierto ±64° hacia afuera | rojo · `RP_RETENIDA` |
| Orientación de la retenida | Fuera del ángulo (bisectriz exterior) si es 1 RS en ángulo; en el eje (hacia atrás) en terminales; en el eje a ambos lados en anclajes 2-RS | — | — |
| Puesta a tierra (PAT) | Tierra con conexión oblicua | (2,547,−2,545)→(4,527,−4,524)→(4,548,−8,924); barras (1,748→7,348, −8,92), (2,33→6,765, −9,92), (2,915→6,185, −10,92), (3,499→5,605, −11,92) | amarillo/dorado · `RP_PTIERRA` |
| Conductor LP | Línea continua (09-91-03), rótulo «3x35 mm² AAAC» y vano en m a mitad de vano | — | azul · `RP_CONDUCTOR`, `RP_VANO` |
| Punto de diseño / seccionamiento existente | Círculo punteado | r ≈ 2,5 | rojo |
| SED aérea monoposte | Triángulo sobre círculo (09-90-12) | — | verde |
| Norte | Bloque N.M. | flecha (0,0),(−2,2,−6),(0,−4,5),(2,2,−6) rellena; círculo (0,−9) r 1,6; cruz ±3,5; eje hasta −14; texto «N.M.» | — |
| Cruce con vía | Marca sobre el eje y código CR-nn | — | marrón · `CRUCES` |
| Faja de servidumbre | Banda a escala (11 m para 22,9 kV, CNE-S Tabla 219) | ancho = 11 m | azul muy claro |

En el **perfil**: terreno (capa `PP_TERRENO`, ocre/café, con relleno de suelo), conductor a flecha máxima
(`PP_CONDUCTOR`, azul), distancia de seguridad (`PP_DIST_SEGURIDAD`, magenta discontinuo), poste
(`PP_POSTE`, rojo, del terreno al punto de amarre), cuadrícula (`PP_GRILLA`) y tabla (`PP_TABLA`).

### Cuadro por poste (planta 1:5 000)

Bloque 21 × 14,87; columna de títulos de 9. Filas de abajo arriba: `P.A.T.` (0–3,62), `Armado` a la
izquierda unido sobre dos filas (3,62–11,12) con **retenida** (3,62–7,37) y **armado** (7,37–11,12) a la
derecha, y `N°` (11,12–14,87). Borde azul, divisiones amarillas, títulos cian, valores verdes.
Se coloca alternando a cada lado del eje, a ~11 mm de papel, con línea guía al poste.
Valores: número de estructura, armado DGE (PS1-3, PA1-3, PA2-3, PR3-3, PTV-3…), retenidas `n-RS` o `–`,
PAT `PAT-1`, `PAT-1C`, `PAT-2` o `–`.

## Leyendas y cuadros

- **Leyenda**: `SÍMBOLO | CANTIDAD | DESCRIPCIÓN` (postes, punto de diseño, PAT, conductor en m,
  retenidas, faja, cruces, curvas de nivel).
- **Leyenda de estructuras – Línea primaria 22,9 kV**: `ESTRUCTURA | ARMADO | POSTE CAC (12m/300 daN) |
  RETENIDA (n-RS) | P.A.T. | CANT.` agrupado por combinación, con `TOTAL DE POSTES`. El plano de
  referencia añade una columna de detalle (equipamiento: cut-out, pararrayos, retención).
- **Cuadro de coordenadas de vértices**: vértice, Este, Norte, progresiva, deflexión con lado (D/I).
- **Datos técnicos**: tensión nominal/máxima, sistema, conductor, longitud, estructuras/vértices,
  EDS y tiro máximo, flecha máxima, zona de carga CNE-S, viento/hielo, distancia al terreno,
  faja de servidumbre, número de cruces.
- **Relación de láminas** (en PG-01) y **clave de láminas** (en cada PL, con la hoja actual resaltada).

## Guitarra del perfil (de abajo arriba)

`PROGRESIVA (km)` · `COTA TERRENO (m)` · `VANO (m)` (a mitad de vano) · `DEFLEXIÓN` · `PUESTA A TIERRA` ·
`RETENIDAS` · `POSTE (L/carga)` · `ARMADO` · `ESTRUCTURA N.º`; textos rotados 90° y alineados con
cada poste. Encima, la **franja de planta**: eje rectificado con faja de servidumbre, postes, retenidas,
PAT, vértices `Vnn Δ=gg°mm'ss" D/I` y cruces `CR-nn`.

## Rótulo (cajetín inferior)

Tabla de revisiones (REV · DESCRIPCIÓN · DIB. · REV. · FECHA) y sistema de coordenadas | institución,
proyecto, plano y tramo en km | proyectista y revisor con línea de firma | DISEÑO · DIBUJO · REVISADO ·
APROBADO · DISTRITO · PROVINCIA · DEPARTAMENTO | ESCALA (H y V en perfiles) · FECHA · REV. · LÁMINA N.º
y «HOJA x DE n». Marco doble con marcas de esquina, margen de encuadernación de 25 mm.

## Unifilar (UN-01)

Red MT existente → punto de diseño (*) → seccionadores fusibles cut-out → reconectador (salida, si
aplica) → pararrayos con PAT → línea (tensión, fases, conductor, longitud, n.º de estructuras, ΔV)
→ pararrayos + cut-out de llegada → red/SED de llegada. Símbolos IEC 60617: fusible (rectángulo
atravesado), interruptor/reconectador (cuadro con «R»), pararrayos (rectángulo con flecha a tierra),
tierra (tres barras). Cuadro de datos: Vn/Vmax, f, sistema, conductor, longitud, MD año 0/20, ΔV,
Pcc y Icc en el punto de diseño, protección, nivel isoceráunico, línea de fuga. Notas de lo que falta
confirmar con la concesionaria.

## Por implementar

1. `dxf::laminas_perfil`: perfil por láminas A3 con guitarra y franja de planta (hoy: una lámina).
2. `dxf::laminas_planta`: plantas 1:5 000 con cuadro por poste como **bloque con atributos**
   (`NUMERO`, `ARMADO`, `RETENIDA`, `PAT`) y bloques `POSTE`, `RETENIDA`, `PAT`, `NM` (DXF R2010).
3. Leyenda y leyenda de estructuras calculadas desde el `Calculo` (cantidades).
4. Unifilar desde los datos del proyecto (equipamiento por estructura).
5. Cajetín con los campos de arriba en `Cajetin` (hoy: proyecto, título, autor, lámina, nota).
6. Exportar PDF de las láminas sin depender de un programa CAD.
