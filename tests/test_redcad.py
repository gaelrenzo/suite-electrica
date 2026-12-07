"""Importar .red de REDCAD: archivos sintéticos (RC0300/RC0303) y, si existen, los ejemplos instalados."""

import math
import struct
from pathlib import Path

import pytest

from suite_electrica.gridcraft import cli
from suite_electrica.gridcraft.red import calcular, cargar
from suite_electrica.gridcraft.redcad import leer, nodos_csv


def sintetico(version: bytes, nodos, tramos) -> bytes:
    b = bytearray(version + bytes([0x2C, 1, 0, 0, 0xFA, 0, 0, 0]))
    b += struct.pack("<i", len(nodos))
    for nid, etq, e, n in nodos:
        b += struct.pack("<iB", nid, len(etq)) + etq.encode()
        b += struct.pack("<iB3d", 0x12, ord("M"), e, n, 0.0).ljust(116, b"\0")
    pos = {x[0]: (x[2], x[3]) for x in nodos}
    b += struct.pack("<i", len(tramos))
    for tid, a, c in tramos:
        b += struct.pack("<3id", tid, a, c, math.dist(pos[a], pos[c])).ljust(43, b"\0")
    return bytes(b + b"\0" * 64)


RC0300 = sintetico(b"RC0300", [(1, "", 767390.0, 8453746.0), (2, "", 767390.0, 8453846.0),
                               (4, "", 767490.0, 8453846.0)], [(1, 1, 2), (2, 2, 4)])


def test_rc0300_ids_no_correlativos():
    n, t = leer(RC0300)
    assert [x[0] for x in n] == [1, 2, 4]
    assert t[1][1:3] == (2, 4) and t[0][3] == pytest.approx(100.0)
    csv = nodos_csv(n, t, "3x35+16/25")
    assert "\n1,,,,0,0,0,767390.000,8453746.000\n" in csv
    assert "\n4,2,100.00,3x35+16/25,0,0,0," in csv


def test_rc0303_etiquetas_repetidas_usan_numero():
    b = sintetico(b"RC0303", [(14, "SED", 0, 0), (15, "P1", 80, 0), (16, "P1", 80, 30)], [(23, 14, 15), (24, 15, 16)])
    csv = nodos_csv(*leer(b), "C")
    assert "\nSED,,," in csv and "\n15,SED,80.00,C," in csv and "\n16,15,30.00,C," in csv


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
        n, t = leer(f.read_bytes())
        assert len(t) + 1 == len(n), f
        xy = {x[0]: (x[2], x[3]) for x in n}
        ok = sum(abs(math.dist(xy[a], xy[c]) - L) < 0.01 for _, a, c, L in t)
        assert ok >= 0.95 * len(t), f
        nodos_csv(n, t, "C")
