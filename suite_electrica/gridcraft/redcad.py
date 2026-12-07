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
from dataclasses import dataclass
from pathlib import Path

from suite_electrica._plantillas import plantillas

COLA_NODO, TRAMO = 116, 43
# Suministro: bytes entre la potencia y la distancia de acometida, y tras el nombre (por versión).
SUMINISTRO = {b"RC0300": (17, 41), b"RC0303": (14, 49), b"RC0306": (14, 49)}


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
    0 = sin conductor BT; red = 2 BT (0 y 1: MT)."""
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
        # carga especial = con nombre (RC0306 guarda 0,4 kW también en los lotes, que no tienen nombre)
        out.append((nodo, kw if b[p + 28 + x] else 0.0))
        p += 29 + x + b[p + 28 + x] + y
    return out, p


def _cargas(b: bytes, desde: int, ids: set[int]):
    """``({nodo: [lotes, kw_ce, lamparas]}, inicio de los suministros)`` o ``(None, None)``. Tras los tramos vienen los suministros
    (lote = sin nombre; carga especial = con nombre y kW), las retenidas (24 B) y las luminarias (32 B)."""
    capas = [SUMINISTRO[b[:6]]] if b[:6] in SUMINISTRO else list(SUMINISTRO.values())
    mejor = None
    for x, y in capas:
        for o in range(desde, len(b) - 4):
            if not (s := _suministros(b, o, ids, x, y)) or not (r := _lista(b, s[1], ids, 24)):
                continue
            if (lum := _lista(b, r[1], ids, 32)) and (mejor is None or len(s[0]) > len(mejor[0])):
                mejor = (s[0], lum[0], o)
    # ponytail: se elige la cadena con más suministros (listas vacías dan falsos positivos);
    # si una versión nueva rompe esto, leer la cabecera del bloque en vez de buscar.
    if mejor is None:
        return None, None
    cargas: dict[int, list[float]] = {}
    for nodo, kw in mejor[0]:
        c = cargas.setdefault(nodo, [0, 0.0, 0])
        if kw > 0:
            c[1] += kw
        else:
            c[0] += 1
    for nodo in mejor[1]:
        cargas.setdefault(nodo, [0, 0.0, 0])[2] += 1
    return cargas, mejor[2]


def _transformadores(b: bytes, hasta: int) -> list[tuple]:
    """Catálogo de transformadores: ``[(nombre, kva, fases, kv_bt)]`` o ``[]``. Entrada: cadena nombre,
    i32, f64 kVA, i32 fases, i32, i32, f64 kV MT, f64 kV BT (fase-fase), f64, 3 cadenas."""
    for o in range(6, hasta - 4):
        n = struct.unpack_from("<i", b, o)[0]
        if not 1 <= n <= 1000:
            continue
        p, out = o + 4, []
        for _ in range(n):
            nombre, p = _cadena(b, p)
            if not nombre or not nombre.isprintable() or p + 48 > len(b):
                break
            kva, fases = struct.unpack_from("<d", b, p + 4)[0], _i32(b, p + 12)
            kv_mt, kv_bt = struct.unpack_from("<2d", b, p + 24)
            if not (0.5 <= kva < 1e5 and 1 <= fases <= 3 and 1 <= kv_mt < 1000 and 0.1 <= kv_bt < 100):
                break
            p += 48
            for _ in range(3):
                _, p = _cadena(b, p)
            out.append((nombre, kva, fases, kv_bt))
        else:
            return out
    return []


def _seds(b: bytes, o: int, ids: set[int], ntr: int):
    """Lista de subestaciones en ``o``: ``([(nodo, transformador)], fin)``. Registro: i32 nodo, i32 n.º,
    u8, i32 circuitos y por cada uno [i32, i32 k, k × i32], i32 m y m × [i32, f64], f64,
    i32 transformador (índice desde 1), 2 f64."""
    n = _i32(b, o)
    if n is None or not 1 <= n <= 1000:
        return None
    p, out = o + 4, []
    for _ in range(n):
        if _i32(b, p) not in ids or (nc := _i32(b, p + 9)) is None or not 0 <= nc <= 50:
            return None
        nodo, p = _i32(b, p), p + 13
        for _ in range(nc):
            if (k := _i32(b, p + 4)) is None or not 0 <= k <= 50:
                return None
            p += 8 + 4 * k
        if (m := _i32(b, p)) is None or not 0 <= m <= 200:
            return None
        p += 4 + 12 * m
        if (tr := _i32(b, p + 8)) is None or not 1 <= tr <= ntr:
            return None
        out.append((nodo, tr))
        p += 28
    return out, p


def _parametros(b: bytes) -> dict:
    """Parámetros de la cabecera (f64 en +27, +35, +44, +68, +76, +92), si son razonables."""
    if len(b) < 100:
        return {}
    calif, kwl = struct.unpack_from("<2d", b, 27)
    fs, fp_sp, fp_ap, fc = (struct.unpack_from("<d", b, o)[0] for o in (44, 68, 76, 92))
    if not (0 < calif < 20 and 0 <= kwl < 1 and 0 < fs <= 1 and 0 < fp_sp <= 1 and 0 < fp_ap <= 1 and 0 <= fc <= 1):
        return {}
    return {"calificacion_kw_lote": calif, "fs_sp": fs, "fp_sp": fp_sp, "fs_ce": 1.0, "kw_lampara": kwl,
            "fs_ap": 1.0, "fp_ap": fp_ap, "factor_carga": fc}


@dataclass
class Redcad:
    nodos: list[tuple]
    """``[(id, etiqueta, este, norte, cota)]``."""
    tramos: list[tuple]
    """Como ``_tramos_en``."""
    catalogo: list[tuple]
    """Como ``_catalogo``."""
    cargas: dict | None
    """Como ``_cargas`` (``None`` si no se hallaron)."""
    seds: list[tuple]
    """``[(nodo, (nombre, kva, fases, kv_bt) o None)]`` en el orden de REDCAD (S.E. N° 01, 02…)."""
    parametros: dict
    """Como ``_parametros``."""


def leer(b: bytes) -> Redcad:
    if not es_redcad(b):
        raise ValueError("no es un archivo de REDCAD (cabecera RC03…)")
    for o in range(6, len(b) - 4):
        if (rn := _nodos_en(b, o)) and (t := _tramos_en(b, rn[1], ids := {x[0] for x in rn[0]})):
            fin = rn[1] + 4 + len(t) * TRAMO
            cargas, ini = _cargas(b, fin, ids)
            trafos = _transformadores(b, o)
            # la lista de subestaciones termina donde empiezan los suministros
            seds = next((r[0] for q in range(fin, ini or fin)
                         if (r := _seds(b, q, ids, len(trafos) or 10_000)) and r[1] == ini), [])
            seds = [(nodo, trafos[i - 1] if i <= len(trafos) else None) for nodo, i in seds]
            return Redcad(rn[0], t, _catalogo(b, o), cargas, seds, _parametros(b))
    raise ValueError(f"versión {b[:6].decode('latin-1')} de REDCAD no reconocida: no se hallaron nodos y tramos")


def _orientar(tramos: list[tuple], raiz: int) -> list[tuple]:
    """Los mismos tramos con ``desde → hasta`` saliendo de ``raiz`` (la subestación)."""
    vecinos: dict[int, list[int]] = {}
    for t in tramos:
        vecinos.setdefault(t[1], []).append(t[2])
        vecinos.setdefault(t[2], []).append(t[1])
    padre, cola = {raiz: None}, [raiz]
    for n in cola:
        for v in vecinos.get(n, []):
            if v not in padre:
                padre[v] = n
                cola.append(v)
    return [t if padre.get(t[2]) == t[1] else (t[0], t[2], t[1], *t[3:]) for t in tramos]


def redes_bt(tramos: list[tuple], seds=()) -> list[tuple]:
    """``[(n.º de SED o None, tramos)]``: una red BT por subestación, en el orden de ``seds`` y con los
    tramos orientados desde ella; luego las redes sin subestación conocida, en el orden del archivo.
    Un tramo es BT si tiene conductor BT y marca de red 2; si ningún tramo lo indica, todo es una red."""
    bt = [t for t in tramos if t[4] > 0 and t[5] == 2] or list(tramos)
    llega = {t[2]: t for t in bt}

    def raiz(n):
        while n in llega:
            n = llega[n][1]
        return n

    grupos: dict[int, list[tuple]] = {}
    for t in bt:
        grupos.setdefault(raiz(t[2]), []).append(t)
    redes, out = list(grupos.values()), []
    for i, (nodo, _) in enumerate(seds):
        if r := next((r for r in redes if any(nodo in t[1:3] for t in r)), None):
            redes.remove(r)
            out.append((i, _orientar(r, nodo)))
    return out + [(None, r) for r in redes]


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


def configuracion(cfg: dict, r: Redcad, sed: int | None, origen: str, primera_fila: str) -> dict:
    """``red.json`` de una red importada: plantilla ``cfg`` + parámetros del proyecto y de su subestación."""
    cfg["fuentes"]["conductores"] = (("PENDIENTE: " if "PENDIENTE" in primera_fila else "")
                                     + f"importado de REDCAD ({origen}): " + primera_fila[23:])
    if r.parametros:
        cfg.update(r.parametros)
        for k in ("calificacion_kw_lote", "fs_sp"):
            cfg["fuentes"][k] = f"REDCAD {origen} (valor del proyecto; verificar contra la norma DGE)"
    trafo = r.seds[sed][1] if sed is not None else None
    if trafo:
        nombre, kva, fases, kv_bt = trafo
        v = kv_bt * 1000
        vfn = v / math.sqrt(3) if fases == 3 else v / 2  # 3ø: V/√3; 1ø y 2ø (440/220 V): V/2
        cfg.update(tension_V=v, tension_fn_V=vfn, tension_ap_V=vfn, transformador_kva=kva, sistema="3F")
        cfg["fuentes"]["transformador"] = f"REDCAD {origen}: {nombre}"
    return cfg


def importar(origen: str | Path, carpeta: str | Path | None = None) -> Path:
    """Crea ``<nombre>_gridcraft/`` junto al ``.red`` (no lo toca) y devuelve su ``red.json``. Una red por
    subestación (S.E. N° 01 en ``red.json`` + ``nodos.csv``; la k-ésima en ``red_SED<k>.json`` +
    ``nodos_SED<k>.csv``). Si la carpeta ya tiene ``red.json`` lo devuelve sin reimportar."""
    origen = Path(origen)
    carpeta = Path(carpeta) if carpeta else origen.with_name(f"{origen.stem}_gridcraft")
    destino = carpeta / "red.json"
    if destino.exists():
        return destino
    r = leer(origen.read_bytes())
    carpeta.mkdir(parents=True, exist_ok=True)
    base = plantillas()
    redes = redes_bt(r.tramos, r.seds)
    usados = {t[4] for _, red in redes for t in red if 0 < t[4] <= len(r.catalogo)}
    if usados:
        (carpeta / "conductores_bt.csv").write_text(conductores_csv(r.catalogo, usados, origen.name),
                                                    encoding="utf-8", newline="\n")
    else:
        shutil.copyfile(base / "conductores_bt.csv", carpeta / "conductores_bt.csv")
    linea = next(x for x in (base / "conductores_bt.csv").read_text("utf-8").splitlines()
                 if x.strip() and not x.startswith("#") and not x.startswith("formacion"))
    conductor = linea.split(",")[0]
    for k, (sed, red) in enumerate(redes, 1):
        suf = "" if k == 1 else f"_SED{k}"
        csv = nodos_csv(r.nodos, red, conductor, r.catalogo, r.cargas)
        (carpeta / f"nodos{suf}.csv").write_text(csv, encoding="utf-8", newline="\n")
        cfg = json.loads((base / "red_proyecto.json").read_text("utf-8"))
        cfg["nombre"] = origen.stem if len(redes) == 1 else (
            f"{origen.stem} - S.E. N° {sed + 1:02d}" if sed is not None else f"{origen.stem} - red {k} de {len(redes)}")
        cfg["nodos"] = f"nodos{suf}.csv"
        cfg = configuracion(cfg, r, sed, origen.name, csv.splitlines()[0])
        (carpeta / f"red{suf}.json").write_text(json.dumps(cfg, ensure_ascii=False, indent=2), encoding="utf-8",
                                                 newline="\n")
    return destino
