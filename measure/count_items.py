#!/usr/bin/env python3
"""Count the public API items of a C++ header (the denominator of the M0 measurement).

The definition is the one of ferrobridge's own M8 measurement (PX4).

Counted once each (deduplicated by USR): free functions and function templates; public
constructors, methods, operators, fields and static constants of classes; enums;
namespace-scope constants.
Not counted: destructors, deleted functions, private/protected members, implicit members.

Usage: python3 measure/count_items.py <header> [clang arguments...]
Needs Homebrew LLVM (libclang and its Python bindings).
"""
import os, subprocess, sys
prefix = subprocess.check_output(["brew", "--prefix", "llvm"], text=True).strip()
ver = f"python{sys.version_info.major}.{sys.version_info.minor}"
sys.path.insert(0, f"{prefix}/lib/{ver}/site-packages")
import clang.cindex as ci
ci.Config.set_library_file(f"{prefix}/lib/libclang.dylib")

header, *args = sys.argv[1:]
tu = ci.Index.create().parse(header, args=["-x", "c++", "-std=c++17", *args])
for d in tu.diagnostics:
    if d.severity >= 3: print("diag:", d)
seen, items = set(), []
K = ci.CursorKind
def public(c):
    return c.access_specifier in (ci.AccessSpecifier.PUBLIC, ci.AccessSpecifier.INVALID)
def visit(c, cls=None):
    for ch in c.get_children():
        if not ch.location.file or os.path.realpath(ch.location.file.name) != os.path.realpath(header):
            continue
        k = ch.kind
        if k == K.NAMESPACE:
            visit(ch); continue
        if k in (K.CLASS_DECL, K.STRUCT_DECL, K.CLASS_TEMPLATE) and ch.is_definition():
            if cls is None or public(ch):
                visit(ch, ch.spelling)
            continue
        if k == K.TYPEDEF_DECL:
            u = ch.underlying_typedef_type.get_declaration()
            if u.kind == K.ENUM_DECL and u.get_usr() not in seen:
                seen.add(u.get_usr()); items.append(("enum", ch.spelling))
            continue
        if k == K.ENUM_DECL and ch.spelling and (cls is None or public(ch)):
            if ch.get_usr() not in seen: seen.add(ch.get_usr()); items.append(("enum", ch.spelling))
            continue
        if cls is not None and not public(ch): continue
        if k in (K.CXX_METHOD, K.CONSTRUCTOR, K.FUNCTION_DECL, K.FUNCTION_TEMPLATE, K.FIELD_DECL, K.VAR_DECL):
            # Constants: const/constexpr variables at namespace scope and public static const members
            # (M8 left out only the static members of type-trait helpers).
            if k == K.VAR_DECL and not ch.type.is_const_qualified(): continue
            if hasattr(ch, "is_deleted_method") and ch.is_deleted_method(): continue
            if ch.get_usr() in seen: continue
            seen.add(ch.get_usr())
            kind = {K.CXX_METHOD: "method", K.CONSTRUCTOR: "constructor", K.FUNCTION_DECL: "function",
                    K.FUNCTION_TEMPLATE: "function template", K.FIELD_DECL: "field", K.VAR_DECL: "constant"}[k]
            items.append((kind, f"{cls + '::' if cls else ''}{ch.spelling}({', '.join(a.type.spelling for a in ch.get_arguments())})" if k not in (K.FIELD_DECL, K.VAR_DECL) else f"{cls}::{ch.spelling}"))
visit(tu.cursor)
from collections import Counter
for i in items: print(*i, sep="\t")
print("TOTAL", len(items), dict(Counter(k for k, _ in items)), sep="\t")
