# Functions used for parsing Python files with YEAST.

from ast import literal_eval
import json
import os
import subprocess
import sys

import semmle.python.parser.ast as parser_ast
from semmle.python import ast
from semmle.python.parser.ast import decode_str, split_string


class Comment(object):
    def __init__(self, text):
        self.text = text

    def __repr__(self):
        return "Comment({})".format(self.text)


class SyntaxErrorNode(object):
    def __init__(self, source):
        self.source = source

    def __repr__(self):
        return "SyntaxErrorNode({})".format(self.source)


kind_to_ast = {
    name: cls
    for name, cls in ast.__dict__.items()
    if isinstance(cls, type) and ast.AstBase in cls.__mro__
}
kind_to_ast["Comment"] = Comment
kind_to_ast["SyntaxErrorNode"] = SyntaxErrorNode

ast_fields = {
    ast.Module: ("body",),
    Comment: ("text",),
    SyntaxErrorNode: ("source",),
    ast.Continue: (),
    ast.Break: (),
    ast.Pass: (),
    ast.Ellipsis: (),
    ast.MatchWildcardPattern: (),
}

ignored_fields = ast.AstBase.__slots__
for name, cls in ast.__dict__.items():
    if name.startswith("_") or not hasattr(cls, "__slots__"):
        continue
    slots = tuple(field for field in cls.__slots__ if field not in ignored_fields)
    if slots:
        ast_fields[cls] = slots

locationless = {
    "and": ast.And,
    "or": ast.Or,
    "not": ast.Not,
    "uadd": ast.UAdd,
    "usub": ast.USub,
    "+": ast.Add,
    "-": ast.Sub,
    "~": ast.Invert,
    "**": ast.Pow,
    "<<": ast.LShift,
    ">>": ast.RShift,
    "&": ast.BitAnd,
    "|": ast.BitOr,
    "^": ast.BitXor,
    "load": ast.Load,
    "store": ast.Store,
    "del": ast.Del,
    "param": ast.Param,
}
locationless.update(parser_ast.TERM_OP_CLASSES)
locationless.update(parser_ast.COMP_OP_CLASSES)
locationless.update(parser_ast.AUG_ASSIGN_OPS)

list_fields = {
    ast.arguments: ("annotations", "defaults", "kw_defaults", "kw_annotations"),
    ast.Assign: ("targets",),
    ast.BoolOp: ("values",),
    ast.Bytes: ("implicitly_concatenated_parts",),
    ast.Call: ("positional_args", "named_args"),
    ast.Case: ("body",),
    ast.Class: ("body",),
    ast.ClassExpr: ("type_parameters", "bases", "keywords"),
    ast.Compare: ("ops", "comparators"),
    ast.comprehension: ("ifs",),
    ast.Delete: ("targets",),
    ast.Dict: ("items",),
    ast.ExceptStmt: ("body",),
    ast.For: ("body",),
    ast.Function: ("type_parameters", "args", "kwonlyargs", "body"),
    ast.Global: ("names",),
    ast.If: ("body",),
    ast.Import: ("names",),
    ast.List: ("elts",),
    ast.Match: ("cases",),
    ast.MatchClassPattern: ("positional", "keyword"),
    ast.MatchMappingPattern: ("mappings",),
    ast.MatchOrPattern: ("patterns",),
    ast.MatchSequencePattern: ("patterns",),
    ast.Module: ("body",),
    ast.Nonlocal: ("names",),
    ast.Print: ("values",),
    ast.Set: ("elts",),
    ast.Str: ("implicitly_concatenated_parts",),
    ast.TemplateString: ("values",),
    ast.JoinedTemplateString: ("strings",),
    ast.TypeAlias: ("type_parameters",),
    ast.Try: ("body", "handlers", "orelse", "finalbody"),
    ast.Tuple: ("elts",),
    ast.While: ("body",),
}


def create_placeholder_args(cls):
    if cls in (ast.Raise, ast.Ellipsis):
        return {}
    args = {
        field: None
        for field in ast_fields[cls]
        if field not in ("is_async", "is_lazy")
    }
    for field in list_fields.get(cls, ()):
        args[field] = []
    if cls in (ast.GeneratorExp, ast.ListComp, ast.SetComp, ast.DictComp):
        del args["function"]
        del args["iterable"]
    return args


def evaluate_string(source_literal):
    prefix, quotes, content = split_string(source_literal, None)
    saved_content = content
    try:
        ends_with_illegal_character = content.endswith(
            quotes[0]
        ) or content.endswith("\\")
        if ends_with_illegal_character:
            content += " "
        value = literal_eval(prefix.strip("fF") + quotes + content + quotes)
    except Exception:
        ends_with_illegal_character = False
        value = saved_content
    if isinstance(value, bytes):
        try:
            value = value.decode(sys.getfilesystemencoding())
        except UnicodeDecodeError:
            value = decode_str(value)
    if ends_with_illegal_character:
        value = value[:-1]
    return value


_SUPPORTED_PLATFORMS = frozenset(("linux64", "linux-arm64", "osx64", "win64"))


def _is_within(path, root):
    try:
        return os.path.commonpath((root, path)) == root
    except ValueError:
        return False


def _packaged_command(extractor_root, platform):
    if platform not in _SUPPORTED_PLATFORMS:
        raise ValueError("Unsupported CodeQL platform {!r}".format(platform))

    tools_root = os.path.realpath(os.path.join(extractor_root, "tools"))
    tools = os.path.realpath(os.path.join(tools_root, platform))
    if not _is_within(tools, tools_root):
        raise ValueError("Platform tools directory escapes extractor tools root")

    ext = ".exe" if platform == "win64" else ""
    executable = os.path.realpath(os.path.join(tools, "yeast-python" + ext))
    if not _is_within(executable, tools):
        raise ValueError("Parser executable escapes platform tools directory")
    return [executable]


_SCRIPT_PATH = os.path.dirname(os.path.realpath(__file__))
_SOURCE_TREE_ROOT = os.path.realpath(
    os.path.join(_SCRIPT_PATH, "../../../yeast-python")
)
_SOURCE_TREE_COMMAND = [
    "cargo",
    "run",
    "--quiet",
    "--release",
    "--manifest-path=" + os.path.join(_SOURCE_TREE_ROOT, "Cargo.toml"),
]


def _parser_command():
    if "CODEQL_EXTRACTOR_PYTHON_ROOT" in os.environ:
        return (
            _packaged_command(
                os.environ["CODEQL_EXTRACTOR_PYTHON_ROOT"],
                os.environ["CODEQL_PLATFORM"],
            ),
            [],
            None,
        )
    return (_SOURCE_TREE_COMMAND, ["--"], _SOURCE_TREE_ROOT)


_LITERAL_KINDS = {
    "string_literal",
    "bytes_literal",
    "integer_literal",
    "boolean_literal",
    "number_literal",
    "variable_literal",
    "python_string_literal",
    "none_literal",
}

_LOCATIONLESS_VALUES = {
    "Add": "+",
    "And": "and",
    "AugLoad": "augload",
    "AugStore": "augstore",
    "BitAnd": "&",
    "BitOr": "|",
    "BitXor": "^",
    "Del": "del",
    "Div": "/",
    "Eq": "==",
    "FloorDiv": "//",
    "Gt": ">",
    "GtE": ">=",
    "In": "in",
    "Invert": "~",
    "Is": "is",
    "IsNot": "is not",
    "LShift": "<<",
    "Load": "load",
    "Lt": "<",
    "LtE": "<=",
    "MatMult": "@",
    "Mod": "%",
    "Mult": "*",
    "Not": "not",
    "NotEq": "!=",
    "NotIn": "not in",
    "Or": "or",
    "Param": "param",
    "Pow": "**",
    "RShift": ">>",
    "Store": "store",
    "Sub": "-",
    "UAdd": "uadd",
    "USub": "usub",
}


def _decode_literal(kind, value):
    if kind in ("string_literal", "variable_literal"):
        return value
    if kind == "bytes_literal":
        return value.encode("latin-1")
    if kind == "integer_literal":
        return int(value)
    if kind == "boolean_literal":
        return value == "true"
    if kind == "number_literal":
        return value
    if kind == "python_string_literal":
        return evaluate_string(value)
    if kind == "none_literal":
        return None
    raise ValueError("Unknown yeast literal kind '{}'".format(kind))


def _decode_output(encoded, path, logger):
    version, root_id, kinds, fields, records = encoded
    if version != 1:
        raise ValueError("Unsupported yeast parser protocol version {}".format(version))

    values = [None] * len(records)
    for node_id, record in enumerate(records):
        (
            kind_id,
            value,
            has_location,
            start_line,
            start_column,
            end_line,
            end_column,
            encoded_fields,
        ) = record
        kind = kinds[kind_id]
        if kind in _LOCATIONLESS_VALUES:
            values[node_id] = _LOCATIONLESS_VALUES[kind]
            continue
        if kind in _LITERAL_KINDS:
            values[node_id] = _decode_literal(kind, value)
            continue

        cls = kind_to_ast[kind]
        expected_fields = ast_fields[cls]
        node = cls(**create_placeholder_args(cls))
        if has_location:
            node.lineno = start_line + 1
            node.col_offset = start_column
            node._end = (end_line + 1, end_column)

        for field_id, multiple, children in encoded_fields:
            field = fields[field_id]
            if field != "parenthesised" and field not in expected_fields:
                logger.warning(
                    "Unknown field {} found in node {}\n".format(field, node_id)
                )

            child_values = [values[child] for child in children]
            if (
                (kind, field)
                in {
                    ("Function", "kwonlyargs"),
                    ("Bytes", "implicitly_concatenated_parts"),
                    ("Str", "implicitly_concatenated_parts"),
                }
                and child_values == [None]
            ):
                setattr(node, field, None)
            elif multiple:
                child_values = [
                    child
                    for child in child_values
                    if not isinstance(child, Comment)
                ]
                if isinstance(node, ast.Compare) and field == "ops":
                    child_values = [
                        locationless[operator]()
                        for operator in child_values
                    ]
                setattr(node, field, child_values)
            elif child_values:
                if len(child_values) != 1:
                    raise ValueError(
                        "Expected one child for {}.{}, got {}".format(
                            kind, field, len(child_values)
                        )
                    )
                child = child_values[0]
                if field == "ctx":
                    child = locationless[child]()
                elif isinstance(node, ast.Num) and field == "n":
                    child = literal_eval(child.rstrip("lL"))
                elif isinstance(node, ast.Name) and field == "variable":
                    child = ast.Variable(child)
                elif field == "op" and child in locationless:
                    child = locationless[child]()
                setattr(node, field, child)

        if (
            isinstance(node, (ast.Str, ast.Bytes))
            and node.s is None
            and node.implicitly_concatenated_parts
        ):
            node.s = "".join(
                decode_str(part.s)
                for part in node.implicitly_concatenated_parts
            )
            node.prefix = node.implicitly_concatenated_parts[0].prefix

        values[node_id] = node

    logger.debug(
        "Read {} nodes from yeast output".format(len(records))
    )
    module = values[root_id]
    if module.body:
        module.lineno = module.body[0].lineno
    else:
        module.lineno = module._end[0]
    return module


def parse(path, source, logger):
    command, command_separator, cwd = _parser_command()
    command_args = command + command_separator + [os.path.abspath(path)]
    process = subprocess.Popen(
        command_args,
        cwd=cwd,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    stdout, stderr = process.communicate(source.encode("utf-8"))
    if process.returncode:
        raise subprocess.CalledProcessError(
            process.returncode, command_args, stdout, stderr
        )

    return _decode_output(json.loads(stdout), path, logger)
