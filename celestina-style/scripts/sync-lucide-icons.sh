#!/usr/bin/env bash

set -euo pipefail

readonly lucide_version="1.27.0"
readonly lucide_base="https://raw.githubusercontent.com/lucide-icons/lucide/${lucide_version}/icons"

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
icon_dir=$(cd -- "$script_dir/../icons" && pwd)
work_dir=$(mktemp -d /tmp/celestina-lucide-XXXXXX)
trap 'rm -rf -- "$work_dir"' EXIT

# Every shipped filename is reproducibly tied to an upstream Lucide glyph,
# except `eject.svg`, a hand-drawn glyph that is not synced.
# Compatibility filenames stay stable for persisted Siderita settings;
# the value after ':' is the canonical filename in the pinned Lucide tag.
icons=(
    app-window:app-window arrow-down:arrow-down arrow-right:arrow-right
    battery-charging:battery-charging binary:binary bookmark-plus:bookmark-plus
    check:check chevron-down:chevron-down chevron-right:chevron-right
    circle-alert:circle-alert clipboard:clipboard
    clipboard-paste:clipboard-paste
    clock-arrow-up:clock-arrow-up cloud:cloud copy:copy eraser:eraser
    eye:eye eye-off:eye-off file:file
    file-archive:file-archive file-braces:file-braces file-code:file-code
    file-image:file-image file-music:file-music file-plus:file-plus
    file-text:file-text file-video-camera:file-video-camera files:files film:film
    folder:folder folder-code:folder-code folder-down:folder-down
    folder-git-2:folder-git-2 folder-heart:folder-heart folder-open:folder-open
    folder-plus:folder-plus folder-sync:folder-sync gamepad-2:gamepad-2
    go-home:house go-next:arrow-right go-previous:arrow-left go-up:arrow-up
    hard-drive:hard-drive hourglass:hourglass image:image info:info key:key
    layout-template:layout-template list-x:list-x loader-circle:loader-circle mail:mail
    media-pause:pause media-play:play media-skip-back:skip-back
    media-skip-forward:skip-forward media-volume:volume-2
    media-pause-fill:pause media-play-fill:play
    media-skip-back-fill:skip-back media-skip-forward-fill:skip-forward
    camera:camera crop:crop pipette:pipette ruler:ruler video:video
    media-volume-muted:volume-x monitor:monitor music:music package:package
    paintbrush:paintbrush pencil:pencil phone:smartphone pin:pin plane:plane plus:plus
    printer:printer
    rotate-ccw:rotate-ccw scissors:scissors search:search settings:sliders-horizontal
    share-2:share-2 smile:smile star:star star-outline:star symlink:link-2
    system-tray:inbox terminal:terminal
    toolbox:tool-case
    type:type unplug:unplug usb:usb user-trash:trash-2 view-details:table-properties
    view-grid:layout-grid view-list:list view-refresh:refresh-cw
    view-sort-ascending:arrow-up-narrow-wide
    view-sort-descending:arrow-down-wide-narrow x:x
    phone-incoming:phone-incoming phone-outgoing:phone-outgoing phone-missed:phone-missed
    phone-call:phone-call qr-code:qr-code hash:hash shield:shield
    # Icon-first actions (2026-09): the verbs the apps used to spell out.
    case-sensitive:case-sensitive chevron-left:chevron-left chevron-up:chevron-up circle-stop:circle-stop corner-down-left:corner-down-left link:link redo:redo-2 replace:replace replace-all:replace-all save:save undo:undo-2 unlink:unlink whole-word:whole-word zoom-in:zoom-in
    # The Rust Fluorita's edit tools (2026-12).
    circle:circle rotate-cw:rotate-cw square:square
    # Turmalina's device kinds (2026-12).
    headphones:headphones keyboard:keyboard mouse:mouse
    # Berilo's generate button (2026-12).
    wand-sparkles:wand-sparkles
    # Berilo's cookie notices and reading mode (2027-01).
    cookie:cookie book-open:book-open
)

for mapping in "${icons[@]}"; do
    destination=${mapping%%:*}
    upstream=${mapping#*:}
    source_file="$work_dir/$destination.svg"
    curl --fail --silent --show-error --location \
        "$lucide_base/$upstream.svg" --output "$source_file"
    # The Rust painter tints a white source with the semantic colour.
    sed -i 's/currentColor/#fff/g' "$source_file"
    # Favorites and the media player's controls use the official geometry as a
    # filled semantic variant.
    if [[ $destination == star || $destination == *-fill ]]; then
        sed -i 's/fill="none"/fill="#fff"/' "$source_file"
    fi
    install -m 0644 "$source_file" "$icon_dir/$destination.svg"
done

printf 'Lucide %s: %d iconos sincronizados.\n' \
    "$lucide_version" "${#icons[@]}"
