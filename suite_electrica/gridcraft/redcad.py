"""Importar proyectos de REDCAD (``.red``, versiones RC0300 y RC0303). Port de ``motor/src/esolutions.rs``.

Formato y límites: ``docs/FORMATO_ESOLUTIONS.md``. Se leen nodos (coordenadas) y tramos
(padre → hijo, longitud); conductores y cargas quedan PENDIENTE.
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


def es_redcad(b: bytes) -> bool:
    return b[:4] == b"RC03"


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
    m = struct.unpack_from("<i", b, o)[0]
    if not 1 <= m <= 50_000 or o + 4 + m * TRAMO > len(b):
        return None
    out = []
    for k in range(m):
        tid, a, c, L = struct.unpack_from("<3id", b, o + 4 + k * TRAMO)
        if a not in ids or c not in ids or not math.isfinite(L):
            return None
        out.append((tid, a, c, L))
    return out


def leer(b: bytes) -> tuple[list[tuple], list[tuple]]:
    """``([(id, etiqueta, este, norte, cota)], [(id, desde, hasta, longitud_m)])``."""
    if not es_redcad(b):
        raise ValueError("no es un archivo de REDCAD (cabecera RC03…)")
    for o in range(6, len(b) - 4):
        if (rn := _nodos_en(b, o)) and (t := _tramos_en(b, rn[1], {x[0] for x in rn[0]})):
            return rn[0], t
    raise ValueError(f"versión {b[:6].decode('latin-1')} de REDCAD no reconocida: no se hallaron nodos y tramos")


def nodos_csv(nodos: list[tuple], tramos: list[tuple], conductor: str) -> str:
    """``nodos.csv`` de GridCraft (mismo texto que la versión Rust)."""
    usadas = Counter(n[1].strip() for n in nodos)
    nombre = {n[0]: (e if (e := n[1].strip()) and usadas[e] == 1 and not set(e) & {",", '"'} else str(n[0]))
              for n in nodos}
    padre = {t[2]: t for t in tramos}
    if len(padre) != len(tramos):
        raise ValueError("REDCAD: un nodo tiene dos tramos de llegada (la red no es radial)")
    if (r := sum(n[0] not in padre for n in nodos)) != 1:
        raise ValueError(f"REDCAD: la red debe tener una sola raíz; hay {r}")
    filas = ["# Importado de REDCAD: geometría y topología. PENDIENTE: conductor real de cada tramo y cargas "
             "(lotes, kw_ce, lamparas).", "nodo,padre,longitud_m,conductor,lotes,kw_ce,lamparas,este,norte"]
    for nid, _, e, n, _ in nodos:
        t = padre.get(nid)
        p, L, c = (nombre[t[1]], f"{t[3]:.2f}", conductor) if t else ("", "", "")
        filas.append(f"{nombre[nid]},{p},{L},{c},0,0,0,{e:.3f},{n:.3f}")
    return "\n".join(filas) + "\n"


def importar(origen: str | Path, carpeta: str | Path | None = None) -> Path:
    """Crea ``<nombre>_gridcraft/`` junto al ``.red`` (no lo toca) y devuelve su ``red.json``.
    Si la carpeta ya tiene ``red.json`` lo devuelve sin reimportar."""
    origen = Path(origen)
    carpeta = Path(carpeta) if carpeta else origen.with_name(f"{origen.stem}_gridcraft")
    destino = carpeta / "red.json"
    if destino.exists():
        return destino
    nodos, tramos = leer(origen.read_bytes())
    carpeta.mkdir(parents=True, exist_ok=True)
    base = plantillas()
    shutil.copyfile(base / "conductores_bt.csv", carpeta / "conductores_bt.csv")
    linea = next(x for x in (base / "conductores_bt.csv").read_text("utf-8").splitlines()
                 if x.strip() and not x.startswith("#") and not x.startswith("formacion"))
    conductor = linea.split(",")[0]
    (carpeta / "nodos.csv").write_text(nodos_csv(nodos, tramos, conductor), encoding="utf-8", newline="\n")
    cfg = json.loads((base / "red_proyecto.json").read_text("utf-8"))
    cfg["nombre"] = origen.stem
    cfg["fuentes"]["conductores"] = (f"PENDIENTE: importado de REDCAD ({origen.name}) sin conductores ni cargas; "
                                     f"todos los tramos con {conductor}")
    destino.write_text(json.dumps(cfg, ensure_ascii=False, indent=2), encoding="utf-8")
    return destino
