# Evidence: the approved preview of Pirita's console mode, pad glyphs, covers and footer

- **Date:** 2026-12-24
- **Scope:** Pirita, documents only: the screenshots of the preview the author approved, the look reference of delivery `PIR-4` ([design](../superpowers/specs/2026-12-24-pirita-console-covers-design.md))
- **Environment:** the author's real session for the approval; the desktop app's built-in browser at 1280×749 for the screenshots; no nest, no app run
- **Artifact:** not applicable: documentation only

## Approval

On 2026-12-24 the author approved the recommended variants:

- 1A: console mode stacks its pieces and scales between 0.72 and 1.
- 2A: a generic pad is drawn by position.
- 2C: the bar shows the device last touched.
- 3A: covers are fetched on their own, in the background.
- 3C: the most voted cover is used, with `"Cambiar portada"` for another.
- 4A: an ellipsis on labels that do not fit.
- Section 5: `view-grid` for `"Gestionar"`, and the pad note removed.

The author asked for the real PlayStation glyphs in place of the self-drawn ones. They come from Kenney's Input Prompts 1.5a (CC0), downloaded on 2026-12-24 at the author's request, and the screenshots show them. The author did not ask for △ to open Opciones.

## Procedure

The built preview was served from `127.0.0.1` and opened at its defaults (the recommended variants, the nest background). Each section was scrolled to its heading and captured.

## Result

`2026-12-24-pirita-console-covers-preview/preview-1.jpg` to `preview-8.jpg` are the header with the approval, section 1 (the author's capture, then 2560×1440 and 1899×1068), section 2 (the glyph sheet and the hint bars), section 3 (the rules, then the fade and the dialog) and section 4.

The page and its sources, including the ten Kenney SVGs and their licence under `pad/`, are in the author's workspace, outside the repository, at `/home/toni/CODIGO/previews/2026-12-24-pir-4/`. It is not linked.

## Limits

The screenshots show the HTML preview at rest. The cover fade and the bar's switch between devices are animated in the page and appear here as one frame. The console mode's background blur and the glass are imitated with CSS. The example covers are abstract gradients. The preview placed the glyphs under `icons/pad/`; the design vendors them as flat `pad-*` names, because semantic icons resolve without subfolders.
