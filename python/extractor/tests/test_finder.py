import logging
import os.path

from semmle.python import finder


def test_builtin_finder_uses_destshared(monkeypatch, tmp_path):
    dynload_path = str(tmp_path)
    module_name = "test_dynamic_module"
    module_path = os.path.join(dynload_path, module_name + ".so")

    monkeypatch.setattr(
        finder.sysconfig,
        "get_config_var",
        lambda name: dynload_path if name == "DESTSHARED" else None,
    )

    def find_module(name):
        if name == "_json":
            return None, None, ("", "", finder.imp.C_BUILTIN)
        if name == module_name:
            return None, module_path, (".so", "rb", finder.imp.C_EXTENSION)
        raise ImportError(name)

    monkeypatch.setattr(finder.imp, "find_module", find_module)

    module = finder.BuiltinFinder(logging.getLogger(__name__)).find(module_name)

    assert isinstance(module, finder.BuiltinModule)
    assert module.name == module_name


def test_builtin_finder_falls_back_to_json_extension(monkeypatch, tmp_path):
    json_path = os.path.join(str(tmp_path), "_json.so")
    monkeypatch.setattr(finder.sysconfig, "get_config_var", lambda name: None)
    monkeypatch.setattr(
        finder.imp,
        "find_module",
        lambda name: (None, json_path, (".so", "rb", finder.imp.C_EXTENSION)),
    )

    builtin_finder = finder.BuiltinFinder(logging.getLogger(__name__))

    assert builtin_finder.dynload_path == finder._canonical_path(str(tmp_path))


def test_builtin_finder_canonicalizes_dynload_paths(monkeypatch, tmp_path):
    configured_path = os.path.join(str(tmp_path), "configured")
    resolved_path = os.path.join(str(tmp_path), "resolved")
    canonical_path = os.path.join(str(tmp_path), "canonical")
    os.mkdir(configured_path)
    os.mkdir(resolved_path)

    monkeypatch.setattr(
        finder.sysconfig,
        "get_config_var",
        lambda name: configured_path if name == "DESTSHARED" else None,
    )
    realpath = finder.os.path.realpath
    aliases = {
        configured_path: canonical_path,
        resolved_path: canonical_path,
    }
    monkeypatch.setattr(
        finder.os.path,
        "realpath",
        lambda path: aliases.get(path, realpath(path)),
    )
    module_name = "test_dynamic_module"
    monkeypatch.setattr(
        finder.imp,
        "find_module",
        lambda name: (
            None,
            os.path.join(resolved_path, module_name + ".so"),
            (".so", "rb", finder.imp.C_EXTENSION),
        ),
    )

    module = finder.BuiltinFinder(logging.getLogger(__name__)).find(module_name)

    assert isinstance(module, finder.BuiltinModule)
