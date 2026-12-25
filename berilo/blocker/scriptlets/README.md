# uBlock Origin scriptlets (bundled)

Source: <https://github.com/gorhill/uBlock> tag `1.78.2` (released 2026-12-23),
directory `src/js/resources/` and three helpers of `src/js/` (`arglist-parser.js`,
`jsonpath.js`, `urlskip.js`), fetched from
`https://raw.githubusercontent.com/gorhill/uBlock/1.78.2/src/js/`.
License: GPL-3.0 (Berilo is GPL-3.0-or-later).

`ubo-1.78.2.json` holds adblock `Resource`s (`fn/javascript` helpers and
`application/javascript` scriptlets) that `src/resources.rs` loads. The file is
pinned by `resources::SHA256`; the `scriptlets_pinned` test fails on any drift.

## Regenerate

```sh
python3 -I berilo/blocker/scriptlets/extract.py <uBO src/js/resources> berilo/blocker/scriptlets/ubo-1.78.2.json <uBO src/js>
```

Then update `SHA256` in `src/resources.rs`. Output is deterministic.

Nothing from uBO is executed, at build or at extraction. `extract.py` reads the
sources as text, matches braces with its own JS scanner and copies each
function body. Each copied definition only gets `node --check` (syntax only).

## Left out

- Trusted scriptlets (`requiresTrust: true`, or a `trusted-` name; uBO refuses
  these for untrusted lists), 35 in all, and anything that depends on them:
  - `prevent-clipboard-write.js`
  - `trusted-click-element.js`
  - `trusted-create-html.js`
  - `trusted-edit-element-object.js`
  - `trusted-edit-inbound-element.js`
  - `trusted-edit-inbound-object.js`
  - `trusted-edit-object-on-getter.js`
  - `trusted-edit-object-on-setter.js`
  - `trusted-edit-outbound-object.js`
  - `trusted-edit-this-object.js`
  - `trusted-json-edit-fetch-request.js`
  - `trusted-json-edit-fetch-response.js`
  - `trusted-json-edit-xhr-request.js`
  - `trusted-json-edit-xhr-response.js`
  - `trusted-json-edit.js`
  - `trusted-jsonl-edit-fetch-response.js`
  - `trusted-jsonl-edit-xhr-response.js`
  - `trusted-override-element-method.js`
  - `trusted-prevent-dom-bypass.js`
  - `trusted-prevent-fetch.js`
  - `trusted-prevent-xhr.js`
  - `trusted-prune-inbound-object.js`
  - `trusted-prune-outbound-object.js`
  - `trusted-replace-argument.js`
  - `trusted-replace-fetch-response.js`
  - `trusted-replace-node-text.js`
  - `trusted-replace-outbound-text.js`
  - `trusted-replace-xhr-response.js`
  - `trusted-set-attr.js`
  - `trusted-set-constant.js`
  - `trusted-set-cookie-reload.js`
  - `trusted-set-cookie.js`
  - `trusted-set-local-storage-item.js`
  - `trusted-set-session-storage-item.js`
  - `trusted-suppress-native-method.js`

## Input SHA-256 (uBO 1.78.2)

```
820b2234576b91a7d71b8ff380a03d604a561a83a0ad7334900d146b616e380d  abort-current-script.js
c8cfbf5f44baa8d80f8150218540d50fce0a6d4f65823ec15648ae105603a90e  attribute.js
5eb0f5c20866149f99537e64959c51c466f9b43cd4fde1682ae0534a4096a4b8  base.js
31cf19e9dd0f6e5c957e9e952647e1bc7094ff603303924625c3c530a009a315  cookie.js
0d8025aa3748395c6d0c7bd1b7487a2d2d8b1632e109b509576341cb7254fedf  create-html.js
b17df68062d8d87240c970763c10e891224961759b6178cb7c58e1ade2ed7bfc  href-sanitizer.js
56887ef336b10aec5319ac62deb9ce4800314d2893cddae512f531e2d18eb161  json-edit.js
e4f13cc99cb4ae8428de4889135ed5f62e30f02c397f3f5f4b2941189bd76ced  json-prune.js
ea2ebb44b8189fb4c98e08a86c2ac6afde781c6b3d6af03195b8fcaeaef89ced  localstorage.js
0b42472114120bd586410d0bbfd912c198de1abb0b3b62d11183ff6b893e5731  noeval.js
fc68ac88bcadc6774c0a1a3d87b142a9062d804dc5f0f87bb18a7d48c690d135  object-prune.js
fca20f23d68dfc906a02838330e26d1123dce48fcdaa086b37dba5c0d5b38e57  parse-replace.js
ce919028953e4cb4a49db61e0649d475ccab7b3cf150c77aeb001305a384b8c8  prevent-addeventlistener.js
ef5762c46a193211b335e0cb2ea439865cb98cb9cd4df8a90b159ddd35a66094  prevent-bab.js
b6e20d9983f55c1592c08c07d46434441a4c36094b0126cb5c2d1d8437090ec1  prevent-clipboard-write.js
904fcae08eb72ea2e1624650c7e24741fc80f717f8c2438367807fbca195821d  prevent-dialog.js
46ab941003b999cb506201c786eaf428e78a4c3e519656f45361d7b0a1b6c887  prevent-fetch.js
18719306c7beb87b5f09d5b241cf2ec893638e3fb96a93d2218cbde217bbee2d  prevent-innerHTML.js
bd7031b200172aca316b489e4b4e95a52e891b1098b83c483a45f8cf7995ac49  prevent-navigation.js
4a5152c4cc9715183bc9e49c4e4e27a87f02b978de89b71c6a1586cc9cc15f95  prevent-settimeout.js
3619684e46f0cfc7a9f48553cc8e8f193c807b61a07e4b9e9a7ff043c242d9bf  prevent-xhr.js
7fb12b6e29dcdae0dcaa5709e76271bf6152eb0dfc7e55894ffceb3eafd8a4ca  proxy-apply.js
788b9ebc880231869ed3e594197dbe493d7e136ffb4d38df4195aab5882ca7bf  replace-argument.js
12daa1b79691095b8ba782b77122ef68923ff2dd1020f3b1b008fc33adf95a6c  run-at.js
83cb27e451df70be39223d45279829e6a0966ad47b6013fa8aea2ae3d265c91b  safe-self.js
64a78f0ba08d9aba641e77e67e8dfea6b7031b69097c14042ae51ca4b676c0ee  scriptlets.js
827d8ca244d2fbcdb967592c9247958e9e6eb7ebbe7186d0165015093ced0ab9  set-constant.js
26b04fa095d81230f46ac90addf6810a01bbf096f06afd14304dfbb9001995e2  shared.js
dd30b098802b23ef0b46c62d9242c0af49997a6d66afac54493791d7fbcee225  spoof-css.js
7a912904f5816f09605cbafa6e40be595e520f96eeb8e267e4f628f29a9767db  stack-trace.js
a064befd7b565681876436f95501d183651fecc6705a0c41b6046840cce3ed68  utils.js
8de2a299d79f51336ebaa5ac66c2c8f73e0ca34dfe562e1e18da557d0b594899  vod.js
2accde5c2b714e96b22e9811cd7accb6a964b5144a26c9586073560e648ead44  ../jsonpath.js
57dbdf89705f59d79bb20189c8b1c784ea4105323d0bcd07eec74e818cc8c106  ../arglist-parser.js
1d71ddafee30b70137e603e32c79b5ae65af65e7b71f4b61ae65301d76216d6d  ../urlskip.js
```
