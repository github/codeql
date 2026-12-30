#!/usr/bin/env python3
"""Regenerate `unified/tools/builtins/stdlib.swift` from a Swift standard-library interface.

The model keeps the documented public API of the `Swift` module with stubbed bodies:

* `#if` blocks are resolved by asking the compiler which conditions hold for the interface's
  target and feature flags.
* Only `public`/`open` declarations are kept, implementation-only attributes are dropped, and
  bodies are replaced by `fatalError()` stubs. Extension and conformance structure is preserved.
* `Builtin` intrinsics, deprecated/obsoleted/unavailable declarations and underscored
  declarations are removed. An underscored type is kept only when remaining API refers to it, or
  when a type relies on it for a public protocol conformance.

Requires `swiftc` and `swift format` (Swift 6 or later). By default the interface is taken from
the active macOS SDK; pass `--interface` to use another file (for example from a downloaded
toolchain).
"""

import argparse
import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / "unified" / "tools" / "builtins" / "stdlib.swift"
SCRIPT = Path(__file__).resolve().relative_to(ROOT).as_posix()
INTERFACE_TARGET = "x86_64-apple-macos"

# Declaration attributes worth keeping in the model; everything else (`@inlinable`,
# `@_semantics`, ...) only matters for code generation.
KEEP_ATTRIBUTES = {
    "available", "frozen", "_disfavoredOverload", "lifetime", "_lifetime", "discardableResult",
    "_nonEphemeral", "unsafe", "freestanding", "attached", "warn_unqualified_access",
    "_addressableForDependencies", "reparentable", "dynamicMemberLookup", "dynamicCallable",
    "propertyWrapper", "resultBuilder", "preconcurrency", "rethrows",
}
SETTER_ACCESSORS = {"set", "willSet", "didSet", "init"}
CONTAINERS = {"source_file", "struct_decl", "class_decl", "enum_decl", "protocol", "extension_decl"}
TYPE_KINDS = {"struct_decl", "class_decl", "enum_decl", "protocol", "typealias", "associated_type_decl"}
NEEDS_ACCESS = {
    "func_decl", "constructor_decl", "subscript_decl", "pattern_binding_decl", "typealias",
    "struct_decl", "class_decl", "enum_decl", "protocol", "macro_decl", "top_level_code_decl",
}
OWNERSHIP_KEYWORDS = {"__consuming", "__owned", "__shared"}
# Underscored identifiers and opaque module references, excluding attributes, member accesses
# and parameter names.
OPAQUE_ID = re.compile(r"(?<![@\w.])(_[A-Za-z_]\w*|Builtin|SwiftShims)\b(?!\s*:(?!:))")
RANGE = re.compile(r"range=\[[^:\]]*:(\d+):(\d+) - line:(\d+):(\d+)\]")
NODE = re.compile(r"^(\s*)\((\w+)(.*)$")
TOKEN = re.compile(r"\w+|[-+*/%<>=!&|^~?.]+|.", re.S)


def run(cmd, **kwargs):
    result = subprocess.run(cmd, capture_output=True, text=True, **kwargs)
    if result.returncode != 0:
        sys.exit(f"command failed: {' '.join(map(str, cmd))}\n{result.stderr[:4000]}")
    return result


# --- Swift parse trees ---------------------------------------------------------------------------


class Node:
    def __init__(self, kind, indent, rest):
        self.kind, self.indent, self.rest, self.children = kind, indent, rest, []
        m = RANGE.search(rest)
        self.range = tuple(int(x) for x in m.groups()) if m else None
        m = re.search(r'"((?:[^"\\]|\\.)*)"', RANGE.sub("", rest))
        self.name = m.group(1) if m else None

    def ranges(self):
        if self.range:
            yield self.range
        for c in self.children:
            yield from c.ranges()

    def span(self):
        rs = list(self.ranges())
        return min(r[:2] for r in rs), max(r[2:] for r in rs)

    def attrs(self):
        return [c for c in self.children if c.kind.endswith("_attr") and c.range]


class Source:
    """Swift source text together with its parse tree (from `swiftc -dump-parse`)."""

    def __init__(self, text, flags, suffix=".swift"):
        self.text = text
        self.offsets = [0]
        for line in text.split("\n"):
            self.offsets.append(self.offsets[-1] + len(line) + 1)
        # Interface files may omit bodies, which only parses as `.swiftinterface`.
        with tempfile.NamedTemporaryFile("w", suffix=suffix) as f:
            f.write(text)
            f.flush()
            out = run(["swiftc", "-frontend", "-dump-parse", "-parse-stdlib", "-module-name", "Swift",
                       *flags, f.name])
        if "error:" in out.stderr:
            sys.exit(f"failed to parse generated Swift:\n{out.stderr[:4000]}")
        self.root, stack = None, []
        for line in out.stdout.split("\n"):
            m = NODE.match(line)
            if not m:
                continue
            node = Node(m.group(2), len(m.group(1)), m.group(3))
            while stack and stack[-1].indent >= node.indent:
                stack.pop()
            if stack:
                stack[-1].children.append(node)
            else:
                self.root = node
            stack.append(node)

    def pos(self, lc):
        return self.offsets[lc[0] - 1] + lc[1] - 1

    def end(self, lc):
        """Offset just past the token starting at `lc` (Swift ranges end at the last token's start)."""
        return TOKEN.match(self.text, self.pos(lc)).end()

    def line_start(self, line):
        return self.offsets[line - 1]

    def span(self, unit):
        spans = [n.span() for n in unit]
        return min(s[0] for s in spans), max(s[1] for s in spans)


def members(container):
    """Group a container's member declarations, joining variable and enum-case declarations."""
    decls = [c for c in container.children
             if c.range and not c.kind.endswith("_attr") and (c.kind.endswith("decl") or c.kind in TYPE_KINDS)]
    units, i = [], 0
    while i < len(decls):
        unit = [decls[i]]
        i += 1
        if unit[0].kind in ("pattern_binding_decl", "top_level_code_decl", "enum_case_decl"):
            follow = "enum_element_decl" if unit[0].kind == "enum_case_decl" else "var_decl"
            while i < len(decls) and decls[i].kind == follow:
                unit.append(decls[i])
                i += 1
        units.append(unit)
    return units


def unit_name(unit):
    for n in unit:
        if n.kind in ("var_decl", "enum_element_decl"):
            return n.name
    return unit[0].name


def bad_availability(nodes):
    for n in nodes:
        for a in n.attrs():
            if a.kind == "available_attr":
                flags = RANGE.sub("", a.rest).split(" message=")[0].split(" rename=")[0]
                if re.search(r"\b(unavailable|deprecated|obsoleted)\b", flags):
                    return True
    return False


def apply_edits(text, edits):
    edits = sorted(set(edits))
    for (s1, e1, _), (s2, e2, _) in zip(edits, edits[1:]):
        assert e1 <= s2, f"overlapping edits: {text[s1:e1]!r} / {text[s2:e2]!r}"
    for start, end, replacement in reversed(edits):
        text = text[:start] + replacement + text[end:]
    return text


def line_removal(src, unit):
    """Edit removing the full lines of a declaration."""
    (a, b), (x, y) = src.span(unit)
    start, end = src.line_start(a), src.end((x, y))
    assert not src.text[start:src.pos((a, b))].strip(" \t@"), f"unexpected text before line {a}"
    assert not src.text[end:src.line_start(x + 1)].strip(), f"unexpected text after line {x}"
    return start, src.line_start(x + 1), ""


# --- Step 1: read the interface and resolve `#if` ------------------------------------------------


def evaluation_flags(interface):
    flags_line = " ".join(re.findall(r"^// swift-module-flags(?:-ignorable)?: (.*)$", interface, re.M))
    tokens, flags = flags_line.split(), []
    for i, tok in enumerate(tokens):
        if tok in ("-target", "-enable-experimental-feature", "-enable-upcoming-feature", "-language-mode"):
            flags += [tok, tokens[i + 1]]
    return flags


def active_conditions(conditions, flags):
    """Evaluate `#if` conditions with the compiler by printing the AST of a probe file."""
    probe = "".join(f"#if {c}\npublic func t{i}() {{}}\n#else\npublic func f{i}() {{}}\n#endif\n"
                    for i, c in enumerate(conditions))
    with tempfile.NamedTemporaryFile("w", suffix=".swift") as f:
        f.write(probe)
        f.flush()
        out = run(["swiftc", "-frontend", "-print-ast", "-parse-stdlib", "-module-name", "Probe", *flags, f.name])
    taken = {int(m.group(2)): m.group(1) == "t" for m in re.finditer(r"func ([tf])(\d+)\(", out.stdout)}
    assert len(taken) == len(conditions), "could not evaluate all #if conditions"
    return {c for i, c in enumerate(conditions) if taken[i]}


def preprocess(interface, flags):
    lines = interface.split("\n")
    directive = re.compile(r"^\s*#(if|elseif|else|endif)\b\s*(.*?)\s*$")
    conditions = sorted({m.group(2) for l in lines if (m := directive.match(l)) and m.group(1) in ("if", "elseif")})
    active = active_conditions(conditions, flags)
    out, stack = [], []  # stack of (parent active, branch taken, current branch active)
    for line in lines:
        m = directive.match(line)
        if m:
            kind, cond = m.groups()
            if kind == "if":
                parent = all(s[2] for s in stack)
                on = parent and cond in active
                stack.append((parent, on, on))
            elif kind == "elseif":
                parent, taken, _ = stack[-1]
                on = parent and not taken and cond in active
                stack[-1] = (parent, taken or on, on)
            elif kind == "else":
                parent, taken, _ = stack[-1]
                stack[-1] = (parent, True, parent and not taken)
            else:
                stack.pop()
            continue
        if all(s[2] for s in stack) and not re.match(r"^(//|import )", line):
            out.append(line)
    text = "\n".join(out)
    text = text.replace("Swift::", "").replace("Builtin::", "Builtin.").replace("SwiftShims::", "SwiftShims.")
    return text


# --- Step 2: keep public declarations and stub their bodies --------------------------------------


def access_level(unit):
    for n in unit:
        for a in n.attrs():
            if a.kind == "access_control_attr":
                return re.search(r"access_level=(\w+)", a.rest).group(1)
    return None


def remove_attributes(src, node, edits):
    for a in node.attrs():
        start = src.pos(a.range[:2])
        if src.text[start - 1] == "@":
            start -= 1
        m = re.match(r"@(\w+)", src.text[start:])
        if not m or m.group(1) in KEEP_ATTRIBUTES:
            continue
        end = src.end(a.range[2:])
        while src.text[end:end + 1] in (" ", "\t"):
            end += 1
        edits.append((start, end, ""))


def accessor_kind(accessor):
    return re.search(r"\b(\w+) for=", accessor.rest).group(1)


def stub_accessors(src, owner, edits):
    accessors = [c for c in owner.children if c.kind == "accessor_decl" and c.range]
    if not accessors:
        return  # stored property
    def body(a):
        return next((c for c in a.children if c.kind == "brace_stmt" and c.range), None)

    def accessor_end(a):
        return max(src.end(a.range[2:]), src.end(body(a).range[2:]) if body(a) else 0)

    first, last = accessors[0], accessors[-1]
    if src.text[src.pos(first.range[:2])] == "{":  # implicit getter: `var x: T { ... }`
        edits.append((src.pos(first.range[:2]), accessor_end(first), "{ fatalError() }"))
        return
    open_brace = src.text.rindex("{", 0, src.pos(first.range[:2]))
    close_brace = src.text.index("}", accessor_end(last))
    kept = [a for a in accessors if not bad_availability([a])]
    parts = []
    for a in kept:
        start = min([src.pos(a.range[:2])] + [src.pos(x.range[:2]) for x in a.attrs()])
        if src.text[start - 1] == "@":
            start -= 1
        header = src.text[start:src.pos(body(a).range[:2]) if body(a) else src.end(a.range[2:])]
        header = re.sub(r"@(\w+)(\([^)]*\))?\s*",
                        lambda m: m.group(0) if m.group(1) in KEEP_ATTRIBUTES else "", header).strip()
        parts.append(f"{header} {{}}" if accessor_kind(a) in SETTER_ACCESSORS else f"{header} {{ fatalError() }}")
    if parts in ([], ["get { fatalError() }"]):
        edits.append((open_brace, close_brace + 1, "{ fatalError() }"))
    else:
        edits.append((open_brace, close_brace + 1, "{\n" + "\n".join(parts) + "\n}"))


def publicize(text, flags):
    src = Source(text, flags, suffix=".swiftinterface")

    def visit(container, edits):
        kept = 0
        in_protocol = container.kind == "protocol"
        for unit in members(container):
            primary = unit[0]
            needs_access = primary.kind in NEEDS_ACCESS and not in_protocol
            if primary.kind == "destructor_decl" or (needs_access and access_level(unit) not in ("public", "open")):
                edits.append(line_removal(src, unit))
                continue
            unit_edits = []
            for n in unit:
                remove_attributes(src, n, unit_edits)
            if not in_protocol:
                if primary.kind in ("func_decl", "constructor_decl"):
                    body = next((c for c in primary.children if c.kind == "brace_stmt"), None)
                    if body:
                        unit_edits.append((src.pos(body.range[:2]), src.end(body.range[2:]), "{ fatalError() }"))
                    else:  # the signature runs to the end of its last line
                        end = src.line_start(primary.range[2] + 1) - 1
                        while src.text[end - 1].isspace():
                            end -= 1
                        unit_edits.append((end, end, " { fatalError() }"))
                for n in unit:
                    if n.kind in ("var_decl", "subscript_decl"):
                        stub_accessors(src, n, unit_edits)
            if primary.kind in CONTAINERS:
                if visit(primary, unit_edits) == 0 and members(primary) and primary.kind == "extension_decl" \
                        and inheritance_clause(header_text(src, unit)) is None:
                    edits.append(line_removal(src, unit))
                    continue
            edits.extend(unit_edits)
            kept += 1
        return kept

    edits = []
    visit(src.root, edits)
    text = apply_edits(src.text, edits)
    return "\n".join(l for l in text.split("\n") if l.strip())


# --- Step 3: keep only documented API -------------------------------------------------------------


def header_text(src, unit):
    """Declaration text without bodies, members, comments or string contents (offsets preserved)."""
    (a, _), (x, y) = src.span(unit)
    start, end = src.line_start(a), src.end((x, y))
    chars = list(src.text[start:end])

    def blank(node):
        (p, q), (r, t) = node.span()
        for k in range(max(src.pos((p, q)) - start, 0), min(src.end((r, t)) - start, len(chars))):
            chars[k] = " "

    def walk(n):
        for c in n.children:
            if not c.range:
                walk(c)
            elif c.kind in ("brace_stmt", "accessor_decl") or (
                    n.kind in CONTAINERS and (c.kind.endswith("decl") or c.kind in TYPE_KINDS)):
                blank(c)
            else:
                walk(c)

    for n in unit:
        walk(n)
    h = re.sub(r'//[^\n]*|"(?:[^"\\\n]|\\.)*"', lambda m: " " * len(m.group(0)), "".join(chars))
    if unit[0].kind in CONTAINERS:
        depth = 0
        for i, ch in enumerate(h):
            depth += {"(": 1, "[": 1, ")": -1, "]": -1}.get(ch, 0)
            if ch == "{" and depth == 0:
                return h[:i]
    return h


def opaque_ids(text):
    return {m.group(1) for m in OPAQUE_ID.finditer(text) if m.group(1) not in OWNERSHIP_KEYWORDS}


def is_underscored(name):
    return bool(name) and name.startswith("_")


def has_underscored_label(name):
    base, _, args = (name or "").partition("(")
    return is_underscored(base) or any(re.match(r"_[A-Za-z_]", a) for a in args.rstrip(")").split(":") if a)


def inheritance_clause(h):
    """Locate the inheritance clause of a type or extension header: (start, end, entries)."""
    m = re.search(r"\b(extension|struct|class|enum|protocol)\s+[\w.]+", h)
    i = m.end()
    if h[i:i + 1] == "<":
        depth = 0
        while True:
            depth += {"<": 1, ">": -1}.get(h[i], 0)
            i += 1
            if depth == 0:
                break
    colon = re.match(r"\s*:", h[i:])
    if not colon:
        return None
    where = re.search(r"\bwhere\b", h[i:])
    end = i + (where.start() if where else len(h[i:].rstrip()))
    while h[end - 1].isspace():
        end -= 1
    entries, depth, current = [], 0, ""
    for ch in h[i + colon.end():end]:
        depth += {"<": 1, "(": 1, "[": 1, ">": -1, ")": -1, "]": -1}.get(ch, 0)
        if ch == "," and depth == 0:
            entries.append(current.strip())
            current = ""
        else:
            current += ch
    entries.append(current.strip())
    return i, end, [re.sub(r"\s+", " ", e) for e in entries]


class Pruner:
    def __init__(self, src):
        self.src = src
        text = src.text
        self.protocol_parents = {
            m.group(1): [p.strip() for p in re.sub(r"\s+", " ", m.group(2)).split(" where ")[0].split(",") if p.strip()]
            for m in re.finditer(r"public protocol (\w+)(?:<[^>]*>)?\s*:([^{]*)\{", text)}
        self.underscored_types = set()

        def collect(n):
            for c in n.children:
                if c.kind in TYPE_KINDS and is_underscored(c.name):
                    self.underscored_types.add(c.name)
                collect(c)

        collect(src.root)

    def public_ancestors(self, protocol, seen=None):
        seen = set() if seen is None else seen
        for parent in self.protocol_parents.get(protocol, []):
            parent = parent.split("<")[0].strip()
            if parent not in seen:
                seen.add(parent)
                self.public_ancestors(parent, seen)
        return {p for p in seen if not p.startswith("_")}

    def needed_for_conformance(self, type_name, entry):
        """Keep an underscored protocol when it is a type's only route to a public protocol."""
        protocol = entry.replace("@unsafe", "").strip()
        wanted = self.public_ancestors(protocol)
        if not wanted:
            return set()
        declared = set()
        pattern = (r"^\s*(?:@\w+(?:\([^)]*\))?\s+)*(?:public\s+)?(?:extension|struct|class|enum)\s+"
                   + re.escape(type_name) + r"\b(?:<[^>{]*>)?\s*:([^{]*)\{")
        for m in re.finditer(pattern, self.src.text, re.M):
            declared |= {d.replace("@unsafe", "").strip() for d in m.group(1).split("where")[0].split(",")}
        declared = {d for d in declared if not d.startswith("_")}
        closure = set(declared)
        for d in declared:
            closure |= self.public_ancestors(d)
        return set() if wanted <= closure else {protocol}

    def compute(self, keep):
        """Removals and inheritance edits given the set of underscored types to keep."""
        src, edits, wants = self.src, [], set()

        def visit(container):
            kept = 0
            for unit in members(container):
                primary, name = unit[0], unit_name(unit)
                remove = (
                    (primary.kind == "enum_decl" and name == "Builtin" and container.kind == "source_file")
                    or bad_availability(unit)
                    or (primary.kind in TYPE_KINDS and is_underscored(name) and name not in keep)
                    or (primary.kind == "extension_decl"
                        and any(is_underscored(c) and c not in keep for c in name.split(".")))
                    or (primary.kind not in TYPE_KINDS | {"extension_decl"} and has_underscored_label(name)))
                if not remove:
                    h = header_text(src, unit)
                    ids = opaque_ids(h)
                    if primary.kind == "macro_decl" or (primary.kind == "typealias" and name == "AnyObject"):
                        ids.discard("Builtin")  # compiler-provided definitions
                    if primary.kind in CONTAINERS:
                        clause = inheritance_clause(h)
                        entries = remaining = []
                        if clause:
                            i, e, entries = clause
                            remaining = [x for x in entries if not (opaque_ids(x) - keep)]
                            if len(remaining) != len(entries):
                                start = src.line_start(src.span(unit)[0][0])
                                edits.append((start + i, start + e, (": " + ", ".join(remaining)) if remaining else ""))
                                for dropped in set(entries) - set(remaining):
                                    wants.update(self.needed_for_conformance(name, dropped))
                            ids = opaque_ids(h[:i] + h[e:])
                        if {"Builtin", "SwiftShims"} & ids:
                            remove = True
                        else:
                            wants.update(ids)
                            n_kept = visit(primary)
                            if primary.kind == "extension_decl" and not remaining and \
                                    (members(primary) and n_kept == 0 or entries and not members(primary)):
                                remove = True
                    elif {"Builtin", "SwiftShims"} & ids:
                        remove = True
                    else:
                        wants.update(ids)
                if remove:
                    edits.append(line_removal(src, unit))
                else:
                    kept += 1
            return kept

        visit(src.root)
        return edits, wants

    def prune(self):
        keep = set()
        while True:
            edits, wants = self.compute(keep)
            new = (wants & self.underscored_types) - keep
            if not new:
                break
            keep |= new
        removed = [(s, e) for s, e, r in edits if not r and self.src.text[s:e].endswith("\n")]
        edits = [(s, e, r) for s, e, r in edits
                 if not any(rs <= s and e <= re_ and (rs, re_) != (s, e) for rs, re_ in removed)]
        return apply_edits(self.src.text, edits), sorted(keep)


# --- Step 4: format -------------------------------------------------------------------------------


def separate_top_level(text, flags):
    src = Source(text, flags)
    lines = text.split("\n")
    starts = {src.span(u)[0][0] for u in members(src.root)}
    return "\n".join(("\n" if i + 1 in starts and i > 0 else "") + l for i, l in enumerate(lines))


def swift_format(text):
    config = {"version": 1, "indentation": {"spaces": 4}, "lineLength": 100, "maximumBlankLines": 1}
    with tempfile.TemporaryDirectory() as d:
        (Path(d) / ".swift-format").write_text(json.dumps(config))
        path = Path(d) / "stdlib.swift"
        path.write_text(text)
        return run(["swift", "format", "--configuration", str(Path(d) / ".swift-format"), str(path)]).stdout


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--interface", type=Path, help="Swift.swiftinterface to read (default: active macOS SDK)")
    args = parser.parse_args()
    interface_path = args.interface
    if interface_path is None:
        sdk = run(["xcrun", "--sdk", "macosx", "--show-sdk-path"]).stdout.strip()
        interface_path = Path(sdk) / "usr/lib/swift/Swift.swiftmodule" / f"{INTERFACE_TARGET}.swiftinterface"
    interface = interface_path.read_text()
    compiler = re.search(r"^// swift-compiler-version: (.*?)(?: effective-[\d.]+)? \(", interface, re.M).group(1)
    target = re.search(r"-target (\S+)", interface).group(1)
    flags = evaluation_flags(interface)

    text = preprocess(interface, flags)
    text = publicize(text, flags)
    text, kept = Pruner(Source(text, flags)).prune()
    text = "\n".join(l for l in text.split("\n") if l.strip())
    text = separate_top_level(text, flags)
    header = (f"// Documented public declarations from the {compiler} standard-library interface ({target}).\n"
              f"// Generated by {SCRIPT}; do not edit by hand.\n"
              "// Extension boundaries and conformances are preserved; bodies are stubs.\n\n")
    text = swift_format(header + text)
    Source(text, flags)  # validate
    OUTPUT.write_text(text)
    print(f"wrote {OUTPUT.relative_to(ROOT)} ({text.count(chr(10))} lines); "
          f"underscored types kept for public API: {', '.join(kept)}")


if __name__ == "__main__":
    main()
