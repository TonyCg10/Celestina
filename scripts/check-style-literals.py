#!/usr/bin/env python3
"""Refuse literal metrics and colours in the production Rust of UI crates (COH-1-J1).

    check-style-literals.py [--root DIR] [project]

Refused:

- a numeric literal other than 0 in the arguments of a call to `padding*`,
  `gap`, `margin`, `radius`, `size`, `width`, `height`, `min_width`,
  `max_width` or a taffy `length`, unless it is 1 (a hairline) or an operand
  of `*` or `/` (a ratio);
- `Rgba {…}`, `Color::…` and `#rrggbb` literals;
- `celestina_tokens` `spacing::*`, `radius::*`, `density::*` and the constants
  that a density or roundness metric replaces; `radius::PILL` is a shape and
  passes.

Only calls are read: a literal in a `const` is not seen. A UI crate is a
package whose dependencies name a Celestina UI, app, paint or Wayland crate;
the token and paint crates are left out, as are tests, examples, benches and
halted projects. `// style: allow <reason>` on the same or the previous line
lets one through; an empty reason is itself refused.

`project` is an id of `docs/projects.toml`. Exit 0 when clean, 1 with one line
`path:line: kind: text` per finding, 2 when the tree cannot be read.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tomllib
from pathlib import Path, PurePosixPath
from typing import NamedTuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

import project_registry  # noqa: E402  (the scripts directory is not a package)

UI_DEPENDENCIES = ("celestina-ui", "celestina-app", "celestina-paint", "celestina-wayland")
EXEMPT_PACKAGES = {"celestina-tokens", "celestina-paint"}
TEST_DIRECTORIES = {"tests", "examples", "benches"}

METRIC_CALLS = {"gap", "margin", "radius", "size", "width", "height", "min_width", "max_width"}
LENGTH_OWNERS = {"LengthPercentage", "LengthPercentageAuto", "Dimension", "style_helpers", "prelude"}

TOKEN_MODULES = {"spacing", "radius", "density"}
SHAPE_CONSTANTS = {"radius::PILL"}
BOUND_CONSTANTS = {
    "control::HEIGHT",
    "control::FIELD_HEIGHT",
    "control::FIELD_RADIUS",
    "control::WINDOW_CAPSULE_BUTTON_HEIGHT",
    "size::ROW_HEIGHT_LG",
    "size::WINDOW_MARGIN",
    "material::layout::FLOATING_ROW_HEIGHT",
    "material::layout::INSET",
    "material::layout::PLATE_PADDING",
    "material::plate::RADIUS",
}

ALLOW = re.compile(r"^//\s*style:\s*allow\b(.*)$")
HEX = re.compile(r"#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6})(?![0-9a-zA-Z_])")

LEXEME = re.compile(
    r"""
    (?P<space>\s+)
  | (?P<line>//[^\n]*)
  | (?P<block>/\*)
  | (?P<raw>(?:b|c)?r(?P<hashes>\#*)".*?"(?P=hashes))
  | (?P<string>(?:b|c)?"(?:[^"\\]|\\.)*")
  | (?P<char>b?'(?:[^'\\\n]|\\[^\n][^'\n]*)')
  | (?P<lifetime>'\w+)
  | (?P<number>0[xob][0-9a-fA-F_]+(?:[iu](?:\d+|size))?
        |\d[\d_]*(?:\.(?![.A-Za-z_])[\d_]*)?(?:[eE][+-]?\d+)?(?:_?(?:[iu](?:\d+|size)|f32|f64))?)
  | (?P<ident>(?:r\#)?[^\W\d]\w*)
  | (?P<punct>::|.)
    """,
    re.VERBOSE | re.DOTALL,
)

OPEN = {"(": ")", "[": "]", "{": "}"}
CLOSE = set(OPEN.values())
ITEM_WORDS = {"fn", "struct", "enum", "mod", "impl", "trait", "use", "const", "static", "type", "let", "macro_rules"}


class Token(NamedTuple):
    kind: str
    text: str
    line: int


class Finding(NamedTuple):
    path: str
    line: int
    kind: str
    text: str


def lex(source: str) -> tuple[list[Token], list[tuple[int, str]]]:
    """Code tokens and line comments, each with its line."""
    tokens: list[Token] = []
    comments: list[tuple[int, str]] = []
    at, line = 0, 1
    while at < len(source):
        match = LEXEME.match(source, at)
        assert match is not None  # `punct` takes any character
        kind, text = match.lastgroup, match.group()
        end = match.end()
        if kind == "block":
            depth = 1
            while depth and end < len(source):
                pair = source[end : end + 2]
                if pair in ("/*", "*/"):
                    depth += 1 if pair == "/*" else -1
                    end += 2
                else:
                    end += 1
        elif kind == "line":
            comments.append((line, text))
        elif kind != "space":
            tokens.append(Token("string" if kind == "raw" else kind, text, line))
        line += source.count("\n", at, end)
        at = end
    return tokens, comments


def closing(tokens: list[Token], start: int) -> int:
    """Index of the bracket that closes the one at `start`."""
    depth = 0
    for index in range(start, len(tokens)):
        text = tokens[index].text
        if text in OPEN:
            depth += 1
        elif text in CLOSE:
            depth -= 1
            if depth == 0:
                return index
    return len(tokens) - 1


def is_test_attribute(body: list[Token]) -> bool:
    """`cfg(test)`, alone or inside `any`/`all`; not `cfg(not(test))` or `cfg_attr`."""
    if not body or body[0].text != "cfg":
        return False
    index = 0
    while index < len(body):
        if body[index].text == "not" and index + 1 < len(body):
            index = closing(body, index + 1)
        elif body[index].text == "test":
            return True
        index += 1
    return False


def item_end(tokens: list[Token], start: int) -> int:
    """Index of the last token of the item, field or statement that begins at `start`."""
    index, item = start, False
    while index < len(tokens):
        text = tokens[index].text
        if text in OPEN:
            end = closing(tokens, index)
            if text == "{":
                return end
            index = end
        elif text in CLOSE:
            return index - 1
        elif text == ";" or (text == "," and not item):
            return index
        item = item or text in ITEM_WORDS
        index += 1
    return len(tokens) - 1


def cut_tests(tokens: list[Token]) -> tuple[list[Token], set[int], list[tuple[str, str | None]]]:
    """Production tokens, the lines cut, and the out-of-line test modules."""
    kept: list[Token] = []
    cut: set[int] = set()
    modules: list[tuple[str, str | None]] = []
    index = 0
    while index < len(tokens):
        if tokens[index].text != "#":
            kept.append(tokens[index])
            index += 1
            continue
        inner = index + 1 < len(tokens) and tokens[index + 1].text == "!"
        bracket = index + (2 if inner else 1)
        if bracket >= len(tokens) or tokens[bracket].text != "[":
            kept.append(tokens[index])
            index += 1
            continue
        # Read the whole run of attributes: `#[path]` may sit on either side of the `cfg`.
        cursor, test, path = index, False, None
        while cursor + 1 < len(tokens) and tokens[cursor].text == "#":
            opening = cursor + (2 if tokens[cursor + 1].text == "!" else 1)
            if tokens[opening].text != "[":
                break
            end = closing(tokens, opening)
            body = tokens[opening + 1 : end]
            test = test or is_test_attribute(body)
            if len(body) == 3 and body[0].text == "path":
                path = body[2].text.strip('"')
            cursor = end + 1
        if not test:
            kept.extend(tokens[index:cursor])
            index = cursor
            continue
        if inner:
            return [], {token.line for token in tokens}, modules
        end = item_end(tokens, cursor)
        words = [token.text for token in tokens[cursor : end + 1]]
        if "mod" in words and words[-1] == ";":
            modules.append((words[words.index("mod") + 1], path))
        cut.update(range(tokens[index].line, tokens[end].line + 1))
        index = end + 1
    return kept, cut, modules


def use_paths(tokens: list[Token], prefix: list[str], out: list[tuple[str, list[str], int]]) -> None:
    """Flattens one use tree into (local name or `*`, full path, line)."""
    path = list(prefix)
    index = 0
    while index < len(tokens):
        token = tokens[index]
        if token.text == "{":
            end = closing(tokens, index)
            depth, begin = 0, index + 1
            for cursor in range(index + 1, end + 1):
                text = tokens[cursor].text
                if cursor == end or (text == "," and depth == 0):
                    use_paths(tokens[begin:cursor], path, out)
                    begin = cursor + 1
                elif text in OPEN:
                    depth += 1
                elif text in CLOSE:
                    depth -= 1
            return
        if token.text == "as" and index + 1 < len(tokens):
            out.append((tokens[index + 1].text, path, token.line))
            return
        if token.text == "*":
            out.append(("*", path, token.line))
            return
        if token.text == "self" and path:
            pass
        elif token.kind == "ident":
            path.append(token.text)
        index += 1
    if path and tokens:
        out.append((path[-1], path, tokens[-1].line))


def split_uses(tokens: list[Token]) -> tuple[list[Token], list[tuple[str, list[str], int]]]:
    code: list[Token] = []
    uses: list[tuple[str, list[str], int]] = []
    index = 0
    while index < len(tokens):
        if tokens[index].text != "use" or tokens[index].kind != "ident":
            code.append(tokens[index])
            index += 1
            continue
        end = index
        while end < len(tokens) and tokens[end].text != ";":
            end += 1
        use_paths(tokens[index + 1 : end], [], uses)
        index = end + 1
    return code, uses


def token_constant(path: list[str]) -> str | None:
    """The refused kind of a full path into the token crate, if it is one."""
    if not path or path[0] != "celestina_tokens":
        return None
    rest = [part for part in path[1:] if part != "generated"]
    if "::".join(rest[:2]) in SHAPE_CONSTANTS:
        return None
    if len(rest) >= 2 and rest[0] in TOKEN_MODULES:
        return f"token:{rest[0]}"
    for length in (2, 3):
        if "::".join(rest[:length]) in BOUND_CONSTANTS:
            return f"token:{rest[0]}"
    return None


def scan_tokens_crate(code: list[Token], uses: list[tuple[str, list[str], int]]) -> list[tuple[int, str]]:
    aliases = {name: path for name, path, _ in uses if name != "*"}
    found = [
        (line, f"token:{rest[0]}")
        for name, path, line in uses
        if name == "*"
        and path[:1] == ["celestina_tokens"]
        and (rest := [part for part in path[1:] if part != "generated"])
        and (rest[0] in TOKEN_MODULES or any(c.startswith("::".join(rest) + "::") for c in BOUND_CONSTANTS))
    ]
    index = 0
    while index < len(code):
        token = code[index]
        if token.kind != "ident" or (index and code[index - 1].text in (".", "::")):
            index += 1
            continue
        parts = [token.text]
        while index + 2 < len(code) and code[index + 1].text == "::" and code[index + 2].kind == "ident":
            parts.append(code[index + 2].text)
            index += 2
        kind = token_constant(aliases.get(parts[0], parts[:1]) + parts[1:])
        if kind:
            found.append((token.line, kind))
        index += 1
    return found


def metric_call(code: list[Token], index: int) -> str | None:
    """The callee name when `code[index]` calls something that takes a metric."""
    name = code[index].text
    before = code[index - 1].text if index else ""
    if code[index].kind != "ident" or before == "fn":
        return None
    if index + 1 >= len(code) or code[index + 1].text != "(":
        return None
    if name.startswith("padding") or name in METRIC_CALLS:
        return name
    if name == "length" and before != ".":
        if before != "::" or code[index - 2].text in LENGTH_OWNERS:
            return name
    return None


def scan_calls(code: list[Token]) -> list[tuple[int, str, int]]:
    """(line of the literal, kind, line of the call) for each literal argument."""
    found: dict[int, tuple[int, str, int]] = {}
    for index in range(len(code)):
        name = metric_call(code, index)
        if name is None:
            continue
        cursor, end = index + 2, closing(code, index + 1)
        while cursor < end:
            token = code[cursor]
            previous = code[cursor - 1]
            if token.text == "[" and (previous.kind == "ident" or previous.text in (")", "]")):
                cursor = closing(code, cursor)  # an index, not a measure
            elif token.text == "from" and previous.text == "::" and code[cursor + 1].text == "(":
                cursor = closing(code, cursor + 1)  # `f32::from(i + 1)` counts, it does not measure
            elif token.kind == "number" and previous.text != "." and not is_exempt(code, cursor):
                # The innermost call wins: it is the last one to see the position.
                found[cursor] = (token.line, f"literal:{name}", code[index].line)
            cursor += 1
    return [found[position] for position in sorted(found)]


def is_exempt(code: list[Token], index: int) -> bool:
    """Zero, a 1 px hairline, or a factor of `*` or `/`."""
    if {code[index - 1].text, code[index + 1].text} & {"*", "/"}:
        return True
    return number_value(code[index].text) in (0, 1)


def number_value(text: str) -> float:
    digits = re.sub(r"_?([iu](\d+|size)|f32|f64)$", "", text).replace("_", "")
    if digits[:2] in ("0x", "0o", "0b"):
        return int(digits, 0)
    return float(digits)


def scan_colours(code: list[Token]) -> list[tuple[int, str]]:
    found: list[tuple[int, str]] = []
    for index, token in enumerate(code):
        after = code[index + 1].text if index + 1 < len(code) else ""
        if token.kind == "string":
            found.extend((token.line, "colour:hex") for _ in HEX.finditer(token.text))
        elif token.text == "Color" and after == "::":
            found.append((token.line, "colour:Color::"))
        elif token.text == "Rgba" and after == "{":
            # Step over a path prefix, then refuse declarations and patterns.
            start = index
            while start >= 2 and code[start - 1].text == "::":
                start -= 2
            before = code[start - 1].text if start else ""
            returns = before == ">" and start >= 2 and code[start - 2].text == "-"
            if before not in ("struct", "enum", "union", "impl", "for", "let") and not returns:
                found.append((token.line, "colour:Rgba"))
    return found


def scan_source(path: str, source: str) -> tuple[list[Finding], list[tuple[str, str | None]]]:
    """The findings of one file and the test modules it declares."""
    tokens, comments = lex(source)
    tokens, cut, modules = cut_tests(tokens)
    code, uses = split_uses(tokens)

    allowed: set[int] = set()
    raw: list[tuple[int, str, int]] = []
    for line, comment in comments:
        match = ALLOW.match(comment)
        if match is None or line in cut:
            continue
        if match.group(1).strip(" :—-"):
            allowed.add(line)
        else:
            raw.append((line, "allow-without-reason", line))

    raw.extend(scan_calls(code))
    raw.extend((line, kind, line) for line, kind in scan_colours(code))
    raw.extend((line, kind, line) for line, kind in scan_tokens_crate(code, uses))

    lines = source.split("\n")
    findings = [
        Finding(path, line, kind, lines[line - 1].strip())
        for line, kind, call in sorted(raw)
        if kind == "allow-without-reason" or not allowed & {line, line - 1, call, call - 1}
    ]
    return findings, modules


def tracked(root: Path) -> list[str]:
    ran = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        cwd=root,
        check=True,
        capture_output=True,
    )
    return sorted({item for item in ran.stdout.decode("utf-8").split("\0") if item})


def packages(root: Path, files: list[str]) -> dict[str, bool]:
    """Every package directory, and whether it is a UI crate."""
    found: dict[str, bool] = {}
    for item in files:
        if PurePosixPath(item).name != "Cargo.toml" or not (root / item).is_file():
            continue
        manifest = tomllib.loads((root / item).read_text(encoding="utf-8"))
        if "package" not in manifest:
            continue
        dependencies = set(manifest.get("dependencies", {}))
        for target in manifest.get("target", {}).values():
            dependencies.update(target.get("dependencies", {}))
        found[PurePosixPath(item).parent.as_posix()] = manifest["package"].get(
            "name"
        ) not in EXEMPT_PACKAGES and any(name.startswith(UI_DEPENDENCIES) for name in dependencies)
    return found


def is_test_path(path: PurePosixPath) -> bool:
    return (
        path.name == "tests.rs"
        or path.name.endswith("_tests.rs")
        or bool(TEST_DIRECTORIES.intersection(path.parts[:-1]))
    )


def module_files(parent: str, name: str, explicit: str | None) -> tuple[str, ...]:
    """Where `mod name;` in `parent` may live: files, then a directory prefix."""
    path = PurePosixPath(parent)
    if explicit is not None:
        return (normalise(path.parent / explicit),)
    base = path.parent if path.name in ("lib.rs", "main.rs", "mod.rs") else path.with_suffix("")
    return (normalise(base / f"{name}.rs"), normalise(base / name) + "/")


def normalise(path: PurePosixPath) -> str:
    parts: list[str] = []
    for part in path.parts:
        if part == "..":
            parts.pop()
        else:
            parts.append(part)
    return "/".join(parts)


def scan_tree(root: Path) -> list[Finding]:
    files = tracked(root)
    crates = packages(root, files)
    registry = root / project_registry.REGISTRY_PATH
    halted = (
        project_registry.halted_projects(project_registry.load_registry(registry))
        if registry.is_file()
        else ()
    )
    findings: list[Finding] = []
    test_modules: list[str] = []
    for item in files:
        path = PurePosixPath(item)
        if path.suffix != ".rs" or path.name == "build.rs" or is_test_path(path):
            continue
        owner = next((p.as_posix() for p in path.parents if p.as_posix() in crates), None)
        if owner is None or not crates[owner] or project_registry.halted_owner(item, halted) is not None:
            continue
        full = root / item
        if full.is_symlink() or not full.is_file():
            continue
        found, modules = scan_source(item, full.read_text(encoding="utf-8"))
        findings.extend(found)
        for name, explicit in modules:
            test_modules.extend(module_files(item, name, explicit))
    return [
        finding
        for finding in findings
        if not any(
            finding.path == module or (module.endswith("/") and finding.path.startswith(module))
            for module in test_modules
        )
    ]


def project_of(root: Path) -> list[tuple[str, str]]:
    """(path, id) of each registered project, deepest first; the suite takes the rest."""
    registry = project_registry.load_registry(root / project_registry.REGISTRY_PATH)
    rows = [(str(project["path"]).rstrip("/"), str(project["id"])) for project in registry.get("projects", ())]
    return sorted(rows, key=lambda row: len(row[0]), reverse=True)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    parser.add_argument("project", nargs="?")
    args = parser.parse_args(argv)
    try:
        findings = scan_tree(args.root)
        if args.project is not None:
            rows = project_of(args.root)
            if args.project not in {name for _, name in rows}:
                print(f"check-style-literals: unknown project {args.project}", file=sys.stderr)
                return 2
            findings = [
                finding
                for finding in findings
                if next((name for path, name in rows if finding.path.startswith(path + "/")), None)
                == args.project
            ]
    except (OSError, UnicodeError, ValueError, subprocess.CalledProcessError) as error:
        print(f"check-style-literals: {error}", file=sys.stderr)
        return 2
    for finding in findings:
        print(f"{finding.path}:{finding.line}: {finding.kind}: {finding.text}")
    if findings:
        print(f"check-style-literals: {len(findings)} findings", file=sys.stderr)
    return 1 if findings else 0


if __name__ == "__main__":
    raise SystemExit(main())
