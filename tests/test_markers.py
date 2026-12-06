import pytest

from a2tools.markers import default_markers_path, load_markers, marker_ref, parse_markers

TEXT = "# a2meter markers\n# format\n100.5\tpull\n\n102.0\t\n"


def test_parse_markers():
    m = parse_markers(TEXT)
    assert [(x.index, x.ts, x.label) for x in m] == [(1, 100.5, "pull"), (2, 102.0, "")]


def test_parse_bad_line():
    with pytest.raises(ValueError, match="line 1"):
        parse_markers("abc\tx\n")


def test_default_path_and_missing_file(tmp_path):
    assert default_markers_path(tmp_path / "x.pcapng") == tmp_path / "x.markers.txt"
    assert load_markers(tmp_path / "missing.markers.txt") == []


def test_marker_ref():
    m = parse_markers(TEXT)
    assert marker_ref(m, 101.0) == 'M1 "pull" +0.500s'
    assert marker_ref(m, 103.0) == "M2 +1.000s"
    assert marker_ref(m, 99.0) == 'M1 "pull" -1.500s'
    assert marker_ref([], 1.0) == ""
