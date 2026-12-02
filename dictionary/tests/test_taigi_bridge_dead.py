"""Converter failures abort the build instead of becoming data.

A bridge failure (dead Node process, missing submodule) raises from every
helper. A row failure (an `error` / null reply for one text) raises
`ConverterRowError`, which the TPS helper re-raises as `TpsResidueError`.
"""

from __future__ import annotations

import pytest

from common import taigi_bridge
from common.romanization import to_numeric_tone
from common.taigi_bridge import (
    BridgeDeadError,
    ConverterRowError,
    ConverterSubmoduleMissingError,
    TpsResidueError,
)

# (helper, exception it raises on a row failure).
_ALL_HELPERS = [
    pytest.param(taigi_bridge.convert_tl_to_poj_strict, ConverterRowError, id="tl_to_poj_strict"),
    pytest.param(taigi_bridge.convert_poj_to_tl_strict, ConverterRowError, id="poj_to_tl_strict"),
    pytest.param(taigi_bridge.convert_tl_to_tps_strict, TpsResidueError, id="tl_to_tps_strict"),
    pytest.param(taigi_bridge.to_tone_number, ConverterRowError, id="to_tone_number"),
    pytest.param(taigi_bridge.to_tone_number_ascii, ConverterRowError, id="to_tone_number_ascii"),
    pytest.param(taigi_bridge.is_valid_romanization, ConverterRowError, id="is_valid_romanization"),
    # numtone stage path: a swallowed death wrote `hó1` into tl_num.
    pytest.param(to_numeric_tone, ConverterRowError, id="to_numeric_tone"),
]


@pytest.fixture
def module_converter(monkeypatch, converter):
    """Make the shared `converter` fixture the module's bridge."""
    monkeypatch.setattr(taigi_bridge, "_converter", converter)
    return converter


@pytest.fixture
def dead_bridge(tmp_path, monkeypatch, module_converter):
    """Make the module converter's Node process print to stderr and exit."""
    script = tmp_path / "dies.js"
    script.write_text('console.error("bridge-stderr-marker"); process.exit(1);\n', encoding="utf-8")
    monkeypatch.setattr(taigi_bridge, "_BATCH_SCRIPT", script)


@pytest.fixture(params=[{"result": None, "error": "boom"}, {}], ids=["error_reply", "null_reply"])
def row_error(request, monkeypatch, module_converter):
    """Answer every request with one of taigi_batch.js's row-failure shapes."""
    monkeypatch.setattr(module_converter, "_call", lambda op, **kwargs: request.param)


@pytest.mark.parametrize(("call", "_row_exception"), _ALL_HELPERS)
def test_dead_bridge_raises_from_every_helper(dead_bridge, call, _row_exception):
    with pytest.raises(BridgeDeadError, match="bridge-stderr-marker"):
        call("hó")


@pytest.mark.parametrize(("call", "_row_exception"), _ALL_HELPERS)
def test_missing_submodule_raises_from_every_helper(monkeypatch, module_converter, call, _row_exception):
    monkeypatch.setattr(
        taigi_bridge, "_CONVERTER_ENTRY_POINTS", (taigi_bridge._SCRIPT_DIR / "absent.js",)
    )
    with pytest.raises(ConverterSubmoduleMissingError):
        call("hó")


def test_node_that_will_not_start_is_a_dead_bridge(monkeypatch, module_converter):
    def no_node(*args, **kwargs):
        raise FileNotFoundError("node")

    monkeypatch.setattr(taigi_bridge.subprocess, "Popen", no_node)
    with pytest.raises(BridgeDeadError, match="could not start node"):
        taigi_bridge.to_tone_number("hó")


@pytest.mark.parametrize(("call", "row_exception"), _ALL_HELPERS)
def test_row_failure_raises(row_error, call, row_exception):
    with pytest.raises(row_exception):
        call("hó")


def test_real_js_error_reply_raises_row_error(module_converter):
    # An unknown source system makes taigi_batch.js answer
    # {"result": null, "error": ...}; the bridge stays alive afterwards.
    with pytest.raises(ConverterRowError, match="bogus"):
        module_converter.convert("hó", "bogus", "poj")
    assert module_converter.convert("hó", "tl", "poj") == "hó"
