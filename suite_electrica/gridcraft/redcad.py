"""Importar proyectos de REDCAD (``.red``, versiones RC0300 y RC0303). Port de ``motor/src/esolutions.rs``.

Formato y límites: ``docs/FORMATO_ESOLUTIONS.md``. Se leen nodos (coordenadas), tramos (padre → hijo,
longitud, conductor, MT/BT), el catálogo de conductores del proyecto y las cargas por poste (lotes,
cargas especiales y luminarias). Cada red BT (una por subestación) se importa por separado.
"""

from __future__ import annotations

import json
import math
import shutil
import struct
from collections import Counter
from pathlib import Path

from suite_electrica._plantillas import plantillas

COLA_NODO, TRAMO = 116, 43
# Suministro: bytes entre la potencia y la distancia de acometida, y tras el nombre (por versión).
SUMINISTRO = {b"RC0300": (17, 41), b"RC0303": (14, 49)}


def es_redcad(b: bytes) -> bool:
    return b[:4] == b"RC03"


def _i32(b: bytes, o: int):
    return struct.unpack_from("<i", b, o)[0] if 0 <= o <= len(b) - 4 else None


def _nodos_en(b: bytes, o: int):
    n = struct.unpack_from("<i", b, o)[0]
    if not 2 <= n <= 50_000:
        return None
    out, r = [], o + 4
    for _ in range(n):
        if r + 5 > len(b):
            return None
        nid, L = struct.unpack_from("<i", b, r)[0], b[r + 4]
        s = r + 5 + L
        if nid <= (out[-1][0] if out else 0) or s + COLA_NODO > len(b):
            return None
        e, nn, z = struct.unpack_from("<3d", b, s + 5)
        if not all(math.isfinite(v) and abs(v) < 1e8 for v in (e, nn, z)):
            return None
        out.append((nid, b[r + 5:s].decode("latin-1"), e, nn, z))
        r = s + COLA_NODO
    return out, r


def _tramos_en(b: bytes, o: int, ids: set[int]):
    """``[(id, desde, hasta, longitud_m, conductor, red)]``: conductor = índice (desde 1) en el catálogo,
    0 = sin conductor BT; red = 0 MT, 1 MT+BT compartida, 2 BT."""
    m = struct.unpack_from("<i", b, o)[0]
    if not 1 <= m <= 50_000 or o + 4 + m * TRAMO > len(b):
        return None
    out = []
    for k in range(m):
        r = o + 4 + k * TRAMO
        tid, a, c, L = struct.unpack_from("<3id", b, r)
        if a not in ids or c not in ids or not math.isfinite(L):
            return None
        out.append((tid, a, c, L, struct.unpack_from("<i", b, r + 20)[0], b[r + 33]))
    return out


def _cadena(b: bytes, p: int):
    return (b[p + 1:p + 1 + b[p]].decode("latin-1"), p + 1 + b[p]) if p < len(b) else (None, p)


def _catalogo(b: bytes, hasta: int) -> list[tuple]:
    """Catálogo de conductores BT del proyecto: ``[(nombre, r, r_ap, k, k_ap, fases)]`` o ``[]``."""
    for o in range(6, hasta - 4):
        n = struct.unpack_from("<i", b, o)[0]
        if not 1 <= n <= 1000:
            continue
        p, out = o + 4, []
        for _ in range(n):
            nombre, p = _cadena(b, p)
            if not nombre or p >= len(b) or not 1 <= b[p] <= 4:
                break
            _, p = _cadena(b, p)
            if p + 68 > len(b):
                break
            r, r_ap, k, k_ap = struct.unpack_from("<4d", b, p + 4)
            fases = struct.unpack_from("<i", b, p + 36)[0]
            desc, p = _cadena(b, p + 68)
            if not (desc or "").startswith("Conductor"):
                break
            out.append((nombre, r, r_ap, k, k_ap, fases))
        else:
            return out
    return []


def _lista(b: bytes, p: int, ids: set[int], tam: int):
    """Lista ``i32 n`` + ``n`` registros de ``tam`` bytes que empiezan con un nodo: ``([nodo], fin)``."""
    n = _i32(b, p)
    if n is None or not 0 <= n <= 100_000 or p + 4 + n * tam > len(b):
        return None
    nodos = [_i32(b, p + 4 + i * tam) for i in range(n)]
    return (nodos, p + 4 + n * tam) if all(x in ids for x in nodos) else None


def _suministros(b: bytes, o: int, ids: set[int], x: int, y: int):
    n = _i32(b, o)
    if n is None or not 1 <= n <= 100_000:
        return None
    p, out = o + 4, []
    for _ in range(n):
        if p + 29 + x > len(b) or (nodo := _i32(b, p)) not in ids:
            return None
        ang, kw = struct.unpack_from("<2d", b, p + 4)
        dist = struct.unpack_from("<d", b, p + 20 + x)[0]
        if not (abs(ang) < 7 and 0 <= kw < 1e4 and 0 <= dist < 1e4):
            return None
        out.append((nodo, kw))
        p += 29 + x + b[p + 28 + x] + y
    return out, p


def _cargas(b: bytes, desde: int, ids: set[int]):
    """``{nodo: [lotes, kw_ce, lamparas]}`` o ``None``. Tras los tramos vienen los suministros
    (lote = sin potencia propia; carga especial = con kW), las retenidas (24 B) y las luminarias (32 B)."""
    capas = [SUMINISTRO[b[:6]]] if b[:6] in SUMINISTRO else list(SUMINISTRO.values())
    mejor = None
    for x, y in capas:
        for o in range(desde, len(b) - 4):
            if not (s := _suministros(b, o, ids, x, y)) or not (r := _lista(b, s[1], ids, 24)):
                continue
            if (lum := _lista(b, r[1], ids, 32)) and (mejor is None or len(s[0]) > len(mejor[0])):
                mejor = (s[0], lum[0])
    # ponytail: se elige la cadena con más suministros (listas vacías dan falsos positivos);
    # si una versión nueva rompe esto, leer la cabecera del bloque en vez de buscar.
    if mejor is None:
        return None
    cargas: dict[int, list[float]] = {}
    for nodo, kw in mejor[0]:
        c = cargas.setdefault(nodo, [0, 0.0, 0])
        if kw > 0:
            c[1] += kw
        else:
            c[0] += 1
    for nodo in mejor[1]:
        cargas.setdefault(nodo, [0, 0.0, 0])[2] += 1
    return cargas


def leer(b: bytes):
    """``(nodos, tramos, catalogo, cargas)``: nodos ``[(id, etiqueta, este, norte, cota)]``, tramos como
    ``_tramos_en``, catálogo como ``_catalogo`` y cargas como ``_cargas`` (``None`` si no se hallaron)."""
    if not es_redcad(b):
        raise ValueError("no es un archivo de REDCAD (cabecera RC03…)")
    for o in range(6, len(b) - 4):
        if (rn := _nodos_en(b, o)) and (t := _tramos_en(b, rn[1], ids := {x[0] for x in rn[0]})):
            return rn[0], t, _catalogo(b, o), _cargas(b, rn[1] + 4 + len(t) * TRAMO, ids)
    raise ValueError(f"versión {b[:6].decode('latin-1')} de REDCAD no reconocida: no se hallaron nodos y tramos")


def redes_bt(tramos: list[tuple]) -> list[list[tuple]]:
    """Tramos de cada red BT (una por subestación), en el orden del archivo. Un tramo es BT si tiene
    conductor BT y no es solo MT; si el archivo no lo indica en ningún tramo, todo es una sola red."""
    bt = [t for t in tramos if t[4] > 0 and t[5] >= 1] or list(tramos)
    llega = {t[2]: t for t in bt}

    def raiz(n):
        while n in llega:
            n = llega[n][1]
        return n

    grupos: dict[int, list[tuple]] = {}
    for t in bt:
        grupos.setdefault(raiz(t[2]), []).append(t)
    return list(grupos.values())


def _num(x: float) -> str:
    """Igual que ``{}`` de Rust para f64 (sin ``.0`` final)."""
    s = repr(float(x))
    return s[:-2] if s.endswith(".0") else s


def _campo(s: str) -> str:
    return f'"{s.replace(chr(34), 2 * chr(34))}"' if "," in s or '"' in s else s


def nodos_csv(nodos: list[tuple], tramos: list[tuple], conductor: str, catalogo=(), cargas=None) -> str:
    """``nodos.csv`` de GridCraft (mismo texto que la versión Rust) con los nodos que tocan ``tramos``.
    El conductor sale del catálogo del proyecto; si falta, se usa ``conductor`` (PENDIENTE)."""
    usadas = Counter(n[1].strip() for n in nodos)
    nombre = {n[0]: (e if (e := n[1].strip()) and usadas[e] == 1 and not set(e) & {",", '"'} else str(n[0]))
              for n in nodos}
    padre = {t[2]: t for t in tramos}
    if len(padre) != len(tramos):
        raise ValueError("REDCAD: un nodo tiene dos tramos de llegada (la red no es radial)")
    usa = set(padre) | {t[1] for t in tramos}
    if (r := sum(n not in padre for n in usa)) != 1:
        raise ValueError(f"REDCAD: la red debe tener una sola raíz; hay {r}")
    ok = all(0 < t[4] <= len(catalogo) for t in tramos)
    filas = [f"# Importado de REDCAD: geometría y topología; conductores {'del proyecto' if ok else 'PENDIENTE'}; "
             f"cargas {'del proyecto' if cargas is not None else 'PENDIENTE (lotes, kw_ce, lamparas)'}.",
             "nodo,padre,longitud_m,conductor,lotes,kw_ce,lamparas,este,norte"]
    for nid, _, e, n, _ in (x for x in nodos if x[0] in usa):
        t = padre.get(nid)
        c = (catalogo[t[4] - 1][0] if 0 < t[4] <= len(catalogo) else conductor) if t else ""
        p, L = (nombre[t[1]], f"{t[3]:.2f}") if t else ("", "")
        lo, kw, la = (cargas or {}).get(nid, (0, 0.0, 0))
        filas.append(f"{nombre[nid]},{p},{L},{_campo(c)},{lo},{_num(kw)},{la},{e:.3f},{n:.3f}")
    return "\n".join(filas) + "\n"


def conductores_csv(catalogo: list[tuple], usados: set[int], origen: str) -> str:
    """``conductores_bt.csv`` con los conductores del proyecto que usan los tramos (índices desde 1)."""
    filas = [f"# Importado de REDCAD ({origen}): R, K y fases tal como los guarda el proyecto. "
             "Verificar contra la ficha del fabricante o la norma DGE.",
             "formacion,k_ohm_km,r_ohm_km,x_ohm_km,k_ap_ohm_km,r_ap_ohm_km,corriente_max_A,fases,fuente"]
    for i in sorted(usados):
        nombre, r, r_ap, k, k_ap, fases = catalogo[i - 1]
        ap = (_num(k_ap), _num(r_ap)) if k_ap > 0 else ("", "")
        filas.append(f"{_campo(nombre)},{_num(k)},{_num(r)},,{ap[0]},{ap[1]},,{fases},{_campo('REDCAD ' + origen)}")
    return "\n".join(filas) + "\n"


def importar(origen: str | Path, carpeta: str | Path | None = None) -> Path:
    """Crea ``<nombre>_gridcraft/`` junto al ``.red`` (no lo toca) y devuelve su ``red.json``. Con varias
    subestaciones, la 2.ª en adelante van en ``red_SED<k>.json`` + ``nodos_SED<k>.csv``.
    Si la carpeta ya tiene ``red.json`` lo devuelve sin reimportar."""
    origen = Path(origen)
    carpeta = Path(carpeta) if carpeta else origen.with_name(f"{origen.stem}_gridcraft")
    destino = carpeta / "red.json"
    if destino.exists():
        return destino
    nodos, tramos, catalogo, cargas = leer(origen.read_bytes())
    carpeta.mkdir(parents=True, exist_ok=True)
    base = plantillas()
    redes = redes_bt(tramos)
    usados = {t[4] for r in redes for t in r if 0 < t[4] <= len(catalogo)}
    if usados:
        (carpeta / "conductores_bt.csv").write_text(conductores_csv(catalogo, usados, origen.name),
                                                    encoding="utf-8", newline="\n")
    else:
        shutil.copyfile(base / "conductores_bt.csv", carpeta / "conductores_bt.csv")
    linea = next(x for x in (base / "conductores_bt.csv").read_text("utf-8").splitlines()
                 if x.strip() and not x.startswith("#") and not x.startswith("formacion"))
    conductor = linea.split(",")[0]
    for k, red in enumerate(redes, 1):
        suf = "" if k == 1 else f"_SED{k}"
        csv = nodos_csv(nodos, red, conductor, catalogo, cargas)
        (carpeta / f"nodos{suf}.csv").write_text(csv, encoding="utf-8", newline="\n")
        cfg = json.loads((base / "red_proyecto.json").read_text("utf-8"))
        cfg["nombre"] = origen.stem if len(redes) == 1 else f"{origen.stem} - SED {k} de {len(redes)}"
        cfg["nodos"] = f"nodos{suf}.csv"
        cfg["fuentes"]["conductores"] = (
            f"PENDIENTE: importado de REDCAD ({origen.name}): " + csv.splitlines()[0][23:]
            + " Verificar sistema, tensión, calificación por lote y factores (no se importan).")
        (carpeta / f"red{suf}.json").write_text(json.dumps(cfg, ensure_ascii=False, indent=2), encoding="utf-8")
    return destino
