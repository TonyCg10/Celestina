# Berilo: the image zoom finds the original (design, BER-29)

Date: 2027-01-01. Author approved the approach in conversation and the download of Image Max URL.

## Problem

`ampliador.js` shows `currentSrc` (or a link that names an image file) and, since BER-28, stretches it to
the chosen percent of the window. Small sources pixelate; a thumbnail that links to a page never shows
the photo behind it; `srcset`'s larger entries are never read.

## Behaviour

1. Resting on an image shows at once what is loaded, at most at its natural size.
2. Larger candidates are then looked for, in this order: the link when it names an image; `srcset` and
   `<picture>` entries; the linked page (same origin only) — `og:image`, `link[rel=image_src]`; generic
   rewrites (size suffix `-800x450`, query `w`, `h`, `width`, `height`, `resize`, `fit`, folder
   `thumb/`); Image Max URL.
3. A candidate replaces the shown picture only if it loads, is larger in both sides and is the same
   picture (below). A failure changes nothing and is silent.
4. `+`, `−`, Ctrl+wheel set a maximum (20–90 % of the window). The picture never passes its natural
   size; at that point the label reads `"tamaño real"`.
5. Berilo remembers, per site, which source won, and tries it first.

"Same picture": aspect ratio within 2 % **and** either the two downscaled to 32×32 greyscale differ by a
mean of at most 12/255, or, when Berilo could not fetch both, the file stem matches. A link to an image
file, and `srcset` entries, need no comparison: the page names them for that image.

## Where things run

| Part | Runs in | Sees |
|---|---|---|
| `ampliador.js` | the page | the page, as today |
| Resolver (generic rewrites + Image Max URL) | one hidden sandboxed view of Berilo's own, its own request context, no network | one URL and a size; returns URLs |
| Comparison | the resolver view | the two images' bytes |
| Candidate bytes | browser process, the GET of `fetch.rs` (https, no cookies, no credentials, cap, deadline) | nothing else |

## Settings

- `image_zoom_originals` (on): `"Buscar la imagen original"`. Off: only rules 1 and 4, plus the link that
  names an image (today's behaviour).
- `image_zoom_linked_page` (on): `"Mirar la página enlazada"`. Help: ``"El sitio ve la visita aunque no hagas clic."``

## Security changes (threat model; approved with this design)

- New bridge messages (hints, no authority). Acted on only from the view in front, after real pointer
  input to it within 2 s, one search per resting pointer, from the main frame or a same-site frame.
- Berilo fetches a URL a page suggested: https only, no cookies, 8 MiB, 5 s, at most 4 per search. The
  page learns only URLs and it can already measure any image it names.
- Third-party code (Image Max URL, Apache-2.0) runs only in the resolver view: never in a page, never in
  the browser process, no network, no bridge beyond the resolver's answer.
- The linked page is fetched by the page itself, same origin, GET, without cookies or HTTP credentials (so a
  resting pointer cannot act in the person's session; a page behind a sign-in gives nothing).
- Per-site memory is browsing trace: not written with history off, cleared with history.

## Third-party file

`userscript_smaller.user.js` from `github.com/qsniyg/maxurl` (3 762 201 bytes, SHA-256
`b520b9e4304c6f126419800233cf47dcd1e23e565bd01f23bc80d0ab104ebf2c`), vendored with its `LICENSE.txt`,
never edited. Updating it is a unit of its own.

## Measured (spike, node 26, bwrap without network)

Loads in 27 ms in a context with no `window`, `document` or `require` (needs `Buffer`, `atob`, `btoa`);
0–28 ms a URL; 67 MB RSS for the whole process. Resolved 10 of 11 samples (Wikimedia, X, Reddit,
WordPress, Amazon, Google, Pinterest, YouTube, Imgur, Unsplash); the unknown CDN is left to the generic
rewrites. Not measured: inside CEF.

## Out of scope

MPIV and Imagus rules, video, galleries, pixels inside CSS backgrounds, original downloads.
