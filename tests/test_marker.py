import pytest

import marker


def test_markers_path_strips_capture_suffix(tmp_path):
    assert marker.markers_path("captures/a.pcapng").as_posix() == "captures/a.markers.txt"
    assert marker.markers_path("captures/a.PCAP").as_posix() == "captures/a.markers.txt"
    assert marker.markers_path("captures/a").as_posix() == "captures/a.markers.txt"


def test_parse_hotkey():
    assert marker.parse_hotkey("F8") == (marker.MOD_NOREPEAT, 0x77)
    mods, vk = marker.parse_hotkey("Ctrl+Shift+F12")
    assert vk == 0x7B
    assert mods == marker.MOD_NOREPEAT | 0x2 | 0x4
    for bad in ("F25", "x", "meta+F8"):
        with pytest.raises(ValueError):
            marker.parse_hotkey(bad)


def test_format_marker_flattens_label():
    assert marker.format_marker(1765000000.1234567, "boss\t1\npull ") == "1765000000.123457\tboss 1 pull\n"


def test_marker_file_writes_and_resumes(tmp_path):
    path = tmp_path / "cap.markers.txt"
    m = marker.MarkerFile(path)
    m.set_label("pull")
    assert m.write(100.0) == (1, "pull")
    assert m.write(101.5) == (2, "")
    lines = path.read_text().splitlines()
    assert lines[0].startswith("#")
    assert lines[-2:] == ["100.000000\tpull", "101.500000\t"]
    assert marker.MarkerFile(path).count == 2
