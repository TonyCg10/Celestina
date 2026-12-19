#!/usr/bin/env bash

set -uo pipefail

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo_root=$(cd -- "$script_dir/../.." && pwd)
cd "$repo_root"

# The QML roots come from docs/projects.toml, never from a list written here:
# a hand-written list cannot notice a newly registered application, and a guard
# that inspects nothing prints OK. The architecture guard reads the same
# registry through the same scanner, and honours the same override.
readonly registry_file="${ARCHITECTURE_REGISTRY_FILE:-$repo_root/docs/projects.toml}"
readonly scanner=scripts/architecture_scanners.py
qml_roots=()
style_root=''

if ! registry_rows=$(python3 "$scanner" registry-qml-projects "$registry_file"); then
    echo "Could not derive the QML roots from $registry_file." >&2
    exit 1
fi
while IFS=$'\t' read -r role _identifier _path qml_root; do
    case $role in
        application | shell) qml_roots+=("$qml_root") ;;
        style)
            # One shared style owns the theme; a second registered module
            # would silently replace the first instead of being inspected.
            if [[ -n $style_root ]]; then
                echo "$registry_file registers more than one shared style: $style_root and $qml_root." >&2
                exit 1
            fi
            style_root=$qml_root
            ;;
    esac
done <<< "$registry_rows"

if [[ -z $style_root ]]; then
    echo "$registry_file declares no shared style." >&2
    exit 1
fi
for root in "${qml_roots[@]}" "$style_root"; do
    if [[ ! -d $root ]]; then
        echo "The registered QML root $root does not exist." >&2
        exit 1
    fi
done
readonly theme_file="$style_root/CelestinaTheme.qml"
# The token data the theme binds to, generated from tokens.toml by
# scripts/gen-tokens.py: it holds the primitive values by construction.
readonly token_data_file="$style_root/CelestinaDesignTokens.qml"

contract_manifest=''
if ! contract_manifest=$(mktemp); then
    echo "Could not create the temporary QML contract manifest." >&2
    exit 1
fi
trap 'rm -f -- "$contract_manifest"' EXIT

if ! find "${qml_roots[@]}" "$style_root" \
    -path '*/build' -prune -o \
    -type f -name '*.qml' \
    ! -path "$theme_file" \
    ! -path "$token_data_file" \
    -print0 > "$contract_manifest"; then
    echo "Could not enumerate the complete QML tree." >&2
    exit 1
fi

contract_files=()
while IFS= read -r -d '' file; do
    contract_files+=("$file")
done < "$contract_manifest"

if ((${#contract_files[@]} == 0)); then
    echo "Found no QML files to audit." >&2
    exit 1
fi

failures=0

if structural_hits=$(python3 "$scanner" qml-style-contract \
    "$theme_file" --token-data "$token_data_file" \
    "${qml_roots[@]}" "$style_root"); then
    if [[ -n $structural_hits ]]; then
        printf '%s\n' "$structural_hits"
        printf 'ERROR: the structural scanner found direct visual values.\n\n' >&2
        failures=1
    fi
else
    printf 'ERROR: the structural scanner could not complete the visual contract.\n\n' >&2
    failures=1
fi

# With no Qt application left (CAL-RUST-2) no consumer can hold a copy.
if ((${#qml_roots[@]} == 0)); then
    copy_hits=''
elif copy_hits=$(python3 "$scanner" style-copies \
    "$style_root" "${qml_roots[@]}"); then
    if [[ -n $copy_hits ]]; then
        printf '%s\n' "$copy_hits"
        printf 'ERROR: a renamed copy bypasses the celestina-style links.\n\n' >&2
        failures=1
    fi
else
    printf 'ERROR: could not compare the shared style with its consumers.\n\n' >&2
    failures=1
fi

check_pattern() {
    local message=$1
    local pattern=$2
    local hits status

    if hits=$(grep -nEH -- "$pattern" "${contract_files[@]}"); then
        :
    else
        status=$?
        if ((status != 1)); then
            printf 'ERROR: grep could not complete the visual contract (%s).\n\n' \
                "$message" >&2
            failures=1
            return
        fi
    fi
    if [[ -n $hits ]]; then
        printf '%s\n' "$hits"
        printf 'ERROR: %s\n\n' "$message" >&2
        failures=1
    fi
}

# CelestinaTheme.qml and the CelestinaDesignTokens.qml it binds to are deliberately
# excluded: they are the canonical place where primitive values (generated from
# tokens.toml) and derivation recipes live. App and component QML consume
# semantic tokens only.
check_pattern \
    'hexadecimal literal outside CelestinaTheme.qml' \
    '#[[:xdigit:]]{3,8}'
check_pattern \
    'named color outside CelestinaTheme.qml; use a semantic token' \
    "(color|border\\.color|selectionColor|selectedTextColor|placeholderTextColor|fillColor)[[:space:]]*:[[:space:]]*['\"][[:alpha:]][[:alnum:]_-]*['\"]"
check_pattern \
    'local color transformation; derive the state in CelestinaTheme.qml' \
    'Qt\.(rgba|darker|lighter|tint)[[:space:]]*\('
check_pattern \
    'ref.* access from a consumer; use a semantic sys.* role' \
    'CelestinaTheme\.ref([^[:alnum:]_]|$)'

# These values affect the visual language globally. Numeric layout coordinates
# remain local by design, but visual anatomy and state must be tokenized.
check_pattern \
    'direct animation duration; use the motion* scale' \
    'duration[[:space:]]*:[[:space:]]*[0-9]'
check_pattern \
    'direct animation curve; use an ease* token' \
    'easing\.type[[:space:]]*:[[:space:]]*Easing\.'
check_pattern \
    'direct type size; use a font* role' \
    'font\.pixelSize[[:space:]]*:[[:space:]]*[0-9]'
check_pattern \
    'direct type weight; use a weight* role' \
    'font\.weight[[:space:]]*:[[:space:]]*[0-9]|Font\.(Normal|Medium|DemiBold|Bold)'
check_pattern \
    'direct type tracking; use a typography token' \
    'font\.letterSpacing[[:space:]]*:[[:space:]]*[0-9]'
check_pattern \
    'direct visual radius; use radius* or a capsule derived from height' \
    'radius[[:space:]]*:[[:space:]]*[0-9]'
check_pattern \
    'direct border thickness; use borderHairline or borderFocus' \
    'border\.width[[:space:]]*:[^;]*[[:space:]?:][1-9][0-9]*(\.[0-9]+)?([[:space:]?:)]|$)'
check_pattern \
    'direct visual padding; use space* or a comp* metric' \
    '(^|[^[:alnum:]_])(leftPadding|rightPadding|topPadding|bottomPadding|padding)[[:space:]]*:[[:space:]]*[1-9][0-9]*(\.[0-9]+)?([[:space:]]|$)'
check_pattern \
    'direct visual opacity; use a state/emphasis token' \
    'opacity[[:space:]]*:[^;]*[[:space:]?:]0\.[0-9]+'

# A colour recipe called with a numeric alpha is a colour derivation spelled
# outside the theme, exactly like `Qt.rgba`. The calls are usually wrapped over
# several lines, so a line-oriented grep cannot see the argument; this reads each
# call's second argument as a whole. A token or an expression that starts with
# one (`CelestinaTheme.decorationOpacitySoft / 3`) is accepted.
if literal_alpha_hits=$(python3 - "${contract_files[@]}" <<'PY'
import re
import sys

CALL = re.compile(r"\b(?:withAlpha|multiplyAlpha)\s*\(")
NUMERIC = re.compile(r"[-+]?(?:[0-9]|\.[0-9])")
OPENERS = {"(": ")", "[": "]", "{": "}"}


def second_argument(text, start):
    """Return the text after the call's first top-level comma, or None."""
    depth = 0
    quote = ""
    index = start
    while index < len(text):
        char = text[index]
        if quote:
            if char == "\\":
                index += 2
                continue
            if char == quote:
                quote = ""
        elif char in "\"'`":
            quote = char
        elif char in OPENERS:
            depth += 1
        elif char in ")]}":
            if depth == 0:
                return None
            depth -= 1
        elif char == "," and depth == 0:
            return text[index + 1 :].lstrip()
        index += 1
    return None


status = 0
for path in sys.argv[1:]:
    try:
        with open(path, encoding="utf-8") as handle:
            text = handle.read()
    except (OSError, UnicodeDecodeError) as error:
        print(f"{path}: {error}", file=sys.stderr)
        status = 2
        continue
    for match in CALL.finditer(text):
        argument = second_argument(text, match.end())
        if argument is not None and NUMERIC.match(argument):
            line = text.count("\n", 0, match.start()) + 1
            source = text.splitlines()[line - 1].strip()
            print(f"{path}:{line}:{source}")
sys.exit(status)
PY
); then
    if [[ -n $literal_alpha_hits ]]; then
        printf '%s\n' "$literal_alpha_hits"
        printf 'ERROR: literal alpha passed to withAlpha/multiplyAlpha; add a theme token\n\n' >&2
        failures=1
    fi
else
    printf 'ERROR: could not complete the literal alpha check.\n\n' >&2
    failures=1
fi

# A top bar's trailing slot carries glyphs, never words (DESIGN §6.1). This
# reads each `trailingData: [ ... ]` list as a whole, and the single-child
# `trailingData: CelestinaButton { ... }` form, and refuses a CelestinaButton
# in either; CelestinaIconButton is the accepted child.
if trailing_hits=$(python3 - "${contract_files[@]}" <<'PY'
import re
import sys

SLOT = re.compile(r"\btrailingData\s*:\s*\[")
TEXT_BUTTON = re.compile(r"(?<![\w.])CelestinaButton\s*\{")
SINGLE = re.compile(r"\btrailingData\s*:\s*CelestinaButton\s*\{")
OPENERS = {"(": ")", "[": "]", "{": "}"}


def list_body(text, start):
    depth = 1
    quote = ""
    index = start
    while index < len(text):
        char = text[index]
        if quote:
            if char == "\\":
                index += 2
                continue
            if char == quote:
                quote = ""
        elif char in "\"'`":
            quote = char
        elif char in OPENERS:
            depth += 1
        elif char in ")]}":
            depth -= 1
            if depth == 0:
                return text[start:index]
        index += 1
    return text[start:]


status = 0
for path in sys.argv[1:]:
    try:
        with open(path, encoding="utf-8") as handle:
            text = handle.read()
    except (OSError, UnicodeDecodeError) as error:
        print(f"{path}: {error}", file=sys.stderr)
        status = 2
        continue
    for slot in SLOT.finditer(text):
        body = list_body(text, slot.end())
        for hit in TEXT_BUTTON.finditer(body):
            line = text.count("\n", 0, slot.end() + hit.start()) + 1
            print(f"{path}:{line}:CelestinaButton inside a top bar's trailing slot")
    for hit in SINGLE.finditer(text):
        line = text.count("\n", 0, hit.start()) + 1
        print(f"{path}:{line}:CelestinaButton inside a top bar's trailing slot")
sys.exit(status)
PY
); then
    if [[ -n $trailing_hits ]]; then
        printf '%s\n' "$trailing_hits"
        printf 'ERROR: a top bar carries icon-only actions; move the words to a dialog\n\n' >&2
        failures=1
    fi
else
    printf 'ERROR: could not complete the trailing-slot check.\n\n' >&2
    failures=1
fi

if ! python3 celestina-style/scripts/check-contrast-contract.py; then
    failures=1
fi

if ((failures)); then
    exit 1
fi

echo "QML visual contract: OK"
