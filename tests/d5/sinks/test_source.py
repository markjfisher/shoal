"""No audio or processes. Check the file-mode argument sent to the C probe."""

from unittest.mock import Mock

import run


def test_gain_source():
    f = run.Comparison.__new__(run.Comparison)
    f.voice = False
    f.names = {}
    f.server = Mock(pid=100)
    f.n = 256
    f.start = Mock(return_value=Mock(pid=200))
    f.dump = lambda: [
        {"type": "test:Node", "info": {"props": {"node.name": "generator"}}}
    ]
    run.probe(f, "generator")
    assert f.start.call_args.args[-2:] == ("1", "generator")
    assert not f.voice


if __name__ == "__main__":
    test_gain_source()
    print("Gain probe uses file input, rack configuration unchanged")
