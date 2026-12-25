# Static extractor: uBO scriptlet sources -> adblock Resource JSON. Never executes uBO code (node --check only).
"""Usage: python3 -I extract.py <uBO src/js/resources dir> <out.json> <uBO src/js dir>"""
import base64
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile

# Helpers uBO keeps one level up, in src/js/, each alone in its file.
EXTERNAL = {"ArglistParser": "arglist-parser.js", "JSONPath": "jsonpath.js", "urlSkip": "urlskip.js"}
ALLOWED_KEYS = {"name", "aliases", "dependencies", "requiresTrust", "world", "fn", "priority"}  # priority: injection order hint, unused by adblock
REGEX_PREV_CHARS = set("(,=:[!&|?{};+-*%<>~^")
REGEX_PREV_WORDS = {"return", "typeof", "case", "in", "of", "delete", "void", "throw", "new", "else", "do"}
CLOSERS = {"(": ")", "[": "]", "{": "}"}


class ScanError(Exception):
    pass


def skip_string(s, i):
    q = s[i]
    i += 1
    while i < len(s):
        c = s[i]
        if c == "\\":
            i += 2
            continue
        if c == q:
            return i + 1
        if c == "\n":
            raise ScanError(f"newline in string at {i}")
        i += 1
    raise ScanError("unterminated string")


def skip_template(s, i):
    i += 1
    while i < len(s):
        c = s[i]
        if c == "\\":
            i += 2
        elif c == "`":
            return i + 1
        elif c == "$" and s[i + 1:i + 2] == "{":
            i = skip_balanced(s, i + 1)
        else:
            i += 1
    raise ScanError("unterminated template")


def skip_regex(s, i):
    i += 1
    in_class = False
    while i < len(s):
        c = s[i]
        if c == "\\":
            i += 2
            continue
        if c == "\n":
            raise ScanError(f"newline in regex at {i}")
        if in_class:
            if c == "]":
                in_class = False
        elif c == "[":
            in_class = True
        elif c == "/":
            i += 1
            while i < len(s) and (s[i].isalnum() or s[i] == "_"):
                i += 1
            return i
        i += 1
    raise ScanError("unterminated regex")


def skip_balanced(s, i):
    """s[i] is an opener; return the index just after its matching closer."""
    stack = [CLOSERS[s[i]]]
    i += 1
    prev = s[i - 1]  # last significant char
    prev_word = ""
    while i < len(s):
        c = s[i]
        if c.isspace():
            i += 1
            continue
        if c == "/" and s[i + 1:i + 2] == "/":
            j = s.find("\n", i)
            i = len(s) if j < 0 else j
            continue
        if c == "/" and s[i + 1:i + 2] == "*":
            j = s.find("*/", i + 2)
            if j < 0:
                raise ScanError("unterminated comment")
            i = j + 2
            continue
        if c in "'\"":
            i = skip_string(s, i)
            prev, prev_word = "'", ""
            continue
        if c == "`":
            i = skip_template(s, i)
            prev, prev_word = "'", ""
            continue
        if c == "/":
            if prev in REGEX_PREV_CHARS or prev_word in REGEX_PREV_WORDS:
                i = skip_regex(s, i)
                prev, prev_word = "'", ""
            else:
                i += 1
                prev, prev_word = c, ""
            continue
        if c in CLOSERS:
            stack.append(CLOSERS[c])
        elif c in ")]}":
            if c != stack.pop():
                raise ScanError(f"mismatched {c} at {i}")
            if not stack:
                return i + 1
        if c.isalnum() or c in "_$":
            j = i
            while j < len(s) and (s[j].isalnum() or s[j] in "_$"):
                j += 1
            prev_word = s[i:j]
            prev = "a"
            i = j
            continue
        prev, prev_word = c, ""
        i += 1
    raise ScanError("unbalanced")


def skip_ws(s, i):
    while True:
        while i < len(s) and s[i].isspace():
            i += 1
        if s.startswith("//", i):
            j = s.find("\n", i)
            i = len(s) if j < 0 else j
        elif s.startswith("/*", i):
            i = s.index("*/", i) + 2
        else:
            return i


DEF_RE = re.compile(r"^(?:export\s+)?(async\s+)?(function|class)\s+([A-Za-z_$][\w$]*)", re.M)
REG_RE = re.compile(r"^(registerScriptlet\(\s*([A-Za-z_$][\w$]*)\s*,\s*|builtinScriptlets\.push\(\s*)(?=\{)", re.M)
TOKEN_RE = re.compile(r"'([^']*)'|\"([^\"]*)\"|([A-Za-z_$][\w$]*)")


def find_defs(src, fname):
    defs = {}
    pos = 0
    while True:
        m = DEF_RE.search(src, pos)
        if not m:
            return defs
        kind, ident = m.group(2), m.group(3)
        i = m.end()
        if kind == "function":
            i = skip_ws(src, i)
            if src[i] != "(":
                raise ScanError(f"{fname}: {ident}: expected (")
            i = skip_balanced(src, i)
            i = skip_ws(src, i)
        else:
            i = skip_ws(src, i)
        if src[i] != "{":
            raise ScanError(f"{fname}: {ident}: expected body, got {src[i:i+20]!r}")
        end = skip_balanced(src, i)
        text = src[m.start():end]
        text = re.sub(r"^export\s+", "", text)
        if ident in defs:
            raise ScanError(f"duplicate definition {ident} in {fname}")
        defs[ident] = {"text": text, "async": bool(m.group(1)), "kind": kind, "file": fname}
        pos = end


def parse_object(obj, where):
    """Parse the flat uBO details object literal."""
    inner = obj[1:-1]
    inner = re.sub(r"^\s*//.*$", "", inner, flags=re.M)
    d = {}
    for km in re.finditer(r"^    (\w+):\s*", inner, re.M):
        key = km.group(1)
        if key not in ALLOWED_KEYS:
            raise ScanError(f"{where}: unknown key {key}")
        rest = inner[km.end():]
        if rest.startswith("["):
            end = skip_balanced(rest, 0)
            items = []
            for tm in TOKEN_RE.finditer(rest[1:end - 1]):
                if tm.group(3):
                    items.append(("id", tm.group(3)))
                else:
                    items.append(("str", tm.group(1) if tm.group(1) is not None else tm.group(2)))
            d[key] = items
        else:
            vm = re.match(r"(?:'([^']*)'|\"([^\"]*)\"|(true|false|\d+)\b|([A-Za-z_$][\w$]*))\s*,?\s*(?:\n|$)", rest)
            if not vm:
                raise ScanError(f"{where}: cannot parse value of {key}")
            if vm.group(3):
                d[key] = vm.group(3) == "true" if vm.group(3) in ("true", "false") else int(vm.group(3))
            elif vm.group(4):
                d[key] = ("id", vm.group(4))
            else:
                d[key] = vm.group(1) if vm.group(1) is not None else vm.group(2)
    return d


def find_regs(src, fname):
    regs = []
    for m in REG_RE.finditer(src):
        start = m.end()
        end = skip_balanced(src, start)
        d = parse_object(src[start:end], f"{fname}@{start}")
        if m.group(2):
            d["fn"] = ("id", m.group(2))
        if "fn" not in d or "name" not in d:
            raise ScanError(f"{fname}@{start}: registration lacks fn or name")
        d["file"] = fname
        regs.append(d)
    return regs


def main(argv):
    if len(argv) not in (3, 4):
        print(__doc__, file=sys.stderr)
        return 2
    src_dir, out_path = argv[1], argv[2]
    ext_dir = argv[3] if len(argv) == 4 else None
    files = sorted(f for f in os.listdir(src_dir) if f.endswith(".js"))
    defs, regs, hashes = {}, [], {}
    for f in files:
        raw = open(os.path.join(src_dir, f), "rb").read()
        hashes[f] = hashlib.sha256(raw).hexdigest()
        text = raw.decode("utf-8")
        for k, v in find_defs(text, f).items():
            if k in defs:
                raise ScanError(f"duplicate definition {k}: {defs[k]['file']} and {f}")
            defs[k] = v
        regs.extend(find_regs(text, f))
    if ext_dir:
        for ident, f in sorted(EXTERNAL.items()):
            raw = open(os.path.join(ext_dir, f), "rb").read()
            hashes["../" + f] = hashlib.sha256(raw).hexdigest()
            found = find_defs(raw.decode("utf-8"), f)
            if ident not in found or ident in defs:
                raise ScanError(f"{f}: no single definition of {ident}")
            defs[ident] = found[ident]

    by_ident, by_name = {}, {}
    for r in regs:
        if r["name"] in by_name:
            raise ScanError(f"duplicate scriptlet name {r['name']}")
        by_name[r["name"]] = r
        ident = r["fn"][1]
        if ident in by_ident:
            raise ScanError(f"function {ident} registered twice")
        by_ident[ident] = r

    for r in regs:
        deps = []
        for kind, v in r.get("dependencies", []):
            if kind == "id":
                if v not in by_ident:
                    raise ScanError(f"{r['name']}: dependency identifier {v} not registered")
                deps.append(by_ident[v]["name"])
            else:
                if v not in by_name:
                    raise ScanError(f"{r['name']}: dependency name {v} not registered")
                deps.append(v)
        r["deps"] = deps
        r["aliases_l"] = [v for _, v in r.get("aliases", [])]
        ident = r["fn"][1]
        r["unavailable"] = False
        if ident in defs:
            r["def"] = defs[ident]
        elif ident in EXTERNAL:
            r["unavailable"] = True
        else:
            raise ScanError(f"{r['name']}: no definition for {ident}")

    # Drop closure: trusted, external-source, or depending on a dropped one.
    reason = {}
    for r in regs:
        # uBO also refuses any "trusted-" name for untrusted lists, even when the flag is absent (trusted-prevent-xhr.js).
        if r.get("requiresTrust") is True or r["name"].startswith("trusted-") or any(a.startswith("trusted-") for a in r["aliases_l"]):
            reason[r["name"]] = "trusted"
        elif r["unavailable"]:
            reason[r["name"]] = "source outside the downloaded set"
    changed = True
    while changed:
        changed = False
        for r in regs:
            if r["name"] in reason:
                continue
            bad = [d for d in r["deps"] if d in reason]
            if bad:
                reason[r["name"]] = "depends on dropped " + ",".join(bad)
                changed = True

    kept = sorted((r for r in regs if r["name"] not in reason), key=lambda r: r["name"])
    out = []
    with tempfile.TemporaryDirectory() as td:
        for r in kept:
            name = r["name"]
            if name.endswith(".fn"):
                mime = "fn/javascript"
            elif name.endswith(".js"):
                mime = "application/javascript"
                if r["def"]["async"] or r["def"]["kind"] != "function":
                    raise ScanError(f"{name}: injectable scriptlet must be a plain function")
            else:
                raise ScanError(f"{name}: unexpected suffix")
            content = r["def"]["text"]
            p = os.path.join(td, "chk.js")
            with open(p, "w", encoding="utf-8") as fh:
                fh.write(content + "\n")
            res = subprocess.run(["node", "--check", p], capture_output=True, text=True)
            if res.returncode != 0:
                raise ScanError(f"{name}: node --check failed: {res.stderr[:400]}")
            out.append({
                "name": name,
                "aliases": r["aliases_l"],
                "kind": {"mime": mime},
                "content": base64.b64encode(content.encode("utf-8")).decode("ascii"),
                **({"dependencies": r["deps"]} if r["deps"] else {}),
            })
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(out, fh, indent=1, ensure_ascii=True)
        fh.write("\n")

    print(f"registered: {len(regs)}  kept: {len(out)}  dropped: {len(reason)}")
    print(f"worlds among kept: " + ", ".join(
        f"{w}={sum(1 for r in kept if r.get('world') == w)}" for w in sorted({r.get('world') for r in kept if r.get('world')})))
    print(f"kept .js: {sum(1 for o in out if o['name'].endswith('.js'))}  .fn: {sum(1 for o in out if o['name'].endswith('.fn'))}")
    for n in sorted(reason):
        print(f"DROPPED {n}: {reason[n]}")
    for f in sorted(hashes):
        print(f"SHA256 {hashes[f]}  {f}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv))
    except (ScanError, OSError, ValueError) as e:
        print(f"error: {e}", file=sys.stderr)
        sys.exit(1)
