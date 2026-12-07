"""Importar .red de REDCAD: archivos sintéticos (RC0300/RC0303, catálogo, cargas y dos subestaciones) y,
si existen, los ejemplos instalados."""

import math
import struct
from pathlib import Path

import pytest

from suite_electrica.gridcraft import cli
from suite_electrica.gridcraft.red import calcular, cargar
from suite_electrica.gridcraft.redcad import conductores_csv, leer, nodos_csv, redes_bt


def _cad(s: str) -> bytes:
    return bytes([len(s.encode())]) + s.encode()


def sintetico(version: bytes, nodos, tramos, catalogo=(), suministros=(), luminarias=()) -> bytes:
    """Igual que ``sintetico`` de ``motor/tests/esolutions.rs``. tramos: ``(id, desde, hasta, conductor, red)``."""
    b = bytearray(version + bytes([0x2C, 1, 0, 0, 0xFA, 0, 0, 0]))
    if catalogo:
        b += struct.pack("<i", len(catalogo))
        for nombre, r, k, k_ap, fases in catalogo:
            b += _cad(nombre) + _cad("a") + struct.pack("<i4di", 0, r, r, k, k_ap, fases) + bytes(28)
            b += _cad(f"Conductor {nombre}")
    b += struct.pack("<i", len(nodos))
    for nid, etq, e, n in nodos:
        b += struct.pack("<i", nid) + _cad(etq) + struct.pack("<iB3d", 0x12, ord("M"), e, n, 0.0).ljust(116, b"\0")
    pos = {x[0]: (x[2], x[3]) for x in nodos}
    b += struct.pack("<i", len(tramos))
    for tid, a, c, cond, red in tramos:
        r = bytearray(struct.pack("<3idi", tid, a, c, math.dist(pos[a], pos[c]), cond).ljust(43, b"\0"))
        r[28], r[33] = 1, red
        b += r
    if suministros:
        x, y = (17, 41) if version == b"RC0300" else (14, 49)
        b += bytes(20) + struct.pack("<i", len(suministros))
        for nodo, kw, nombre in suministros:
            b += struct.pack("<i2d", nodo, 0.5, kw) + b"\1" * x + struct.pack("<d", 12.0) + _cad(nombre) + bytes(y)
        b += struct.pack("<ii", 0, len(luminarias)) + b"".join(struct.pack("<i", n) + bytes(28) for n in luminarias)
    return bytes(b + b"\0" * 64)


RC0300 = sintetico(b"RC0300", [(1, "", 767390.0, 8453746.0), (2, "", 767390.0, 8453846.0),
                               (4, "", 767490.0, 8453846.0)], [(1, 1, 2, 0, 0), (2, 2, 4, 0, 0)])


def test_rc0300_ids_no_correlativos():
    r = leer(RC0300)
    n, t, cat, car = r.nodos, r.tramos, r.catalogo, r.cargas
    assert [x[0] for x in n] == [1, 2, 4] and cat == [] and car is None
    assert t[1][1:3] == (2, 4) and t[0][3] == pytest.approx(100.0)
    assert len(redes_bt(t, r.seds)) == 1  # sin marcas MT/BT: una sola red
    csv = nodos_csv(n, t, "3x35+16/25")
    assert "conductores PENDIENTE; cargas PENDIENTE" in csv
    assert "\n1,,,,0,0,0,767390.000,8453746.000\n" in csv
    assert "\n4,2,100.00,3x35+16/25,0,0,0," in csv


def test_rc0303_etiquetas_repetidas_usan_numero():
    b = sintetico(b"RC0303", [(14, "SED", 0, 0), (15, "P1", 80, 0), (16, "P1", 80, 30)],
                  [(23, 14, 15, 0, 0), (24, 15, 16, 0, 0)])
    r = leer(b)
    csv = nodos_csv(r.nodos, r.tramos, "C")
    assert "\nSED,,," in csv and "\n15,SED,80.00,C," in csv and "\n16,15,30.00,C," in csv


@pytest.mark.parametrize("version", [b"RC0300", b"RC0303", b"RC0306"])
def test_catalogo_cargas_y_subestaciones(version):
    """MT 1→2→5; SED A en 2 con BT 2→3→4; SED B en 5 con BT 6→5 (se reorienta desde la SED)."""
    b = sintetico(version, [(1, "RP", 0, 0), (2, "", 0, 100), (3, "", 0, 140), (4, "", 30, 140), (5, "", 500, 100),
                            (6, "", 540, 100)],
                  [(1, 1, 2, 0, 0), (2, 2, 3, 3, 2), (3, 3, 4, 2, 2), (4, 2, 5, 1, 1), (5, 6, 5, 1, 2)],
                  [("1x16/25", 1.91, 3.53, 0.0, 1), ("NYY 2x2,5", 7.4, 15.1, 0.0, 2), ("3x16+1x16/25", 1.91, 3.553, 3.535, 3)],
                  [(3, 0.4, ""), (3, 0.0, ""), (4, 1.5, "Carga Especial 3ø"), (4, 0.0, ""), (6, 0.0, "")], [3, 6])  # lote sin nombre con 0,4 kW (RC0306)
    r = leer(b)
    n, cat, car = r.nodos, r.catalogo, r.cargas
    redes = [x[1] for x in redes_bt(r.tramos, [(5, None), (2, None)])]
    assert [len(x) for x in redes] == [1, 2]  # la MT (red 0 y 1) queda fuera
    redes = redes[::-1]
    a = nodos_csv(n, redes[0], "X", cat, car)
    assert a.startswith("# Importado de REDCAD: geometría y topología; conductores del proyecto; cargas del proyecto.\n")
    assert "\n2,,,,0,0,0," in a and "\n3,2,40.00,3x16+1x16/25,2,0,1," in a
    assert '\n4,3,30.00,"NYY 2x2,5",1,1.5,0,' in a and "\nRP," not in a and "\n5," not in a
    assert "\n6,5,40.00,1x16/25,1,0,1," in nodos_csv(n, redes[1], "X", cat, car)
    c = conductores_csv(cat, {x[4] for red in redes for x in red}, "P.red")
    assert '\n"NYY 2x2,5",15.1,7.4,,,,,2,REDCAD P.red\n' in c
    assert "\n3x16+1x16/25,3.553,1.91,,3.535,1.91,,3,REDCAD P.red\n" in c


def test_rechaza_lo_que_no_es_redcad():
    for b in (b'{"nombre": 1}', b"RC0300 sin tablas"):
        with pytest.raises(ValueError):
            leer(b)


def test_importar_y_calcular_sin_tocar_el_original(tmp_path):
    red = tmp_path / "Localidad.red"
    red.write_bytes(RC0300)
    assert cli.main(["importar", str(red)]) == 0
    assert red.read_bytes() == RC0300
    r = calcular(cargar(red))  # abrir el .red directamente usa la carpeta importada
    assert len(r.tramos) == 2
    assert any("importado de REDCAD" in a for a in r.avisos)
    assert (tmp_path / "Localidad_gridcraft" / "red.json").exists()


@pytest.mark.skipif(not Path(r"C:\esolutions").exists(), reason="sin REDCAD instalado")
def test_ejemplos_instalados():
    archivos = list(Path(r"C:\esolutions").rglob("*.red"))
    assert archivos
    for f in archivos:
        r = leer(f.read_bytes())
        n, t, cat, car = r.nodos, r.tramos, r.catalogo, r.cargas
        assert len(t) + 1 == len(n), f
        xy = {x[0]: (x[2], x[3]) for x in n}
        ok = sum(abs(math.dist(xy[x[1]], xy[x[2]]) - x[3]) < 0.01 for x in t)
        assert ok >= 0.95 * len(t), f
        assert cat and car is not None, f
        redes = [x[1] for x in redes_bt(t, r.seds)]
        assert all("PENDIENTE" not in nodos_csv(n, red, "C", cat, car) for red in redes), f
        if f.name == "RedUrbanoRural.red":  # contraste con CaidaTension.xls de REDCAD (lotes, kW CE por SED)
            tot = [tuple(map(sum, zip(*(car.get(i, [0, 0.0, 0])[:2] for i in {i for x in red for i in x[1:3]}))))
                   for red in redes]
            assert tot == [(22, 12.5), (17, 3.5), (23, 9.5), (11, 0.0)]  # S.E. N° 01 a 04
            assert [s[1][1] for s in r.seds] == [25.0, 10.0, 15.0, 5.0]  # índice desde 1 (ver docs)
            assert {k: r.parametros[k] for k in ("calificacion_kw_lote", "fs_sp", "kw_lampara", "factor_carga")} == {
                "calificacion_kw_lote": 0.4, "fs_sp": 0.5, "kw_lampara": 0.06, "factor_carga": 0.3}
