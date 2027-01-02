// What a click on a cookie notice would mean: how a control reads, how a switch stands, and whether a save is safe (design 3.3).
// language-contract: allow-non-english
// The word lists are the notices' own words. Nothing here clicks. Joined after
// the engine in one function scope by berilo/consent/src/script.rs.

// Lower case, no accents, one space, no arrows or dots at the ends: page text
// and the lists below alike.
function plain(text) {
    return String(text ?? "")
        .normalize("NFD").replace(/\p{M}/gu, "").toLowerCase()
        .replace(/[’'`´]/g, " ").replace(/\s+/g, " ")
        .replace(/^[^\p{L}\p{N}€$£¥]+|[^\p{L}\p{N}€$£¥]+$/gu, "");
}

// stems: how a word starts. words: a whole word. inside: anywhere, for
// scripts that do not part words. exact: the whole text.
function lexicon({stems = "", words = "", inside = "", exact = ""}) {
    const list = (text, by) => text.split(by).map(plain).filter(Boolean);
    return {
        stems: list(stems, /\s+/), words: new Set(list(words, /\s+/)),
        inside: list(inside, /\s+/), exact: new Set(list(exact, "|")),
    };
}

const ACCEPT = lexicon({
    stems: `accept agree allow acept permit autoriz autoris aceit concord akzept annehm erlaub zulass
        accett toesta godta godkän godkend tillad tillåt tillat aksepter hyväks salli suostu akceptuj
        zaakceptuj zgadzam zezwól zezwal přijm přijím prijm prijím souhlas súhlas povol elfogad engedély
        приня прийня прием приемам соглас съглас разреш погодж дозвол αποδέχ αποδεχ αποδοχ συμφων επιτρέ
        prihva prihvać slaže dopust sprejm dovoli strinjam sutink priim leisti piekri pieņem atļaut
        nõustu luba kabul onayl onart`,
    words: `consentir consenti consento consiento zustimmen zustimme stimme einwilligen einwillige
        einverstanden akkoord samtykke samtycker samtyck entendido vale compris verstanden
        begrepen rozumiem rozumím understood`,
    inside: "同意 許可 受け入れ 承諾 接受 允许 允許 동의 허용 수락 قبول أوافق موافق קבל אישור מסכים",
    exact: `ok|okay|yes|sí|si|oui|ja|got it|i understand|understand|fine|that's fine|sounds good|consent
        |i consent|continue|continue to site|close and continue|enable all|all cookies|yes to all
        |de acuerdo|estoy de acuerdo|continuar|activar todo|activar todas|todas las cookies|d'accord
        |continuer|tout activer|weiter|alle aktivieren|alle cookies|va bene|ho capito|continua
        |abilita tutto|zgoda|sta toe|alles aan|jag förstår|jeg forstår|rendben|sunt de acord|izin ver`,
});
const REJECT = lexicon({
    stems: `reject refus declin deny disagree rechaz deneg rejeit recus ablehn verweiger rifiut nega
        weiger afwijz afvis avvis avslå hylk kiellä odrzuć odmów odmít odmiet zamít elutas resping
        refuz отказ отхвърл отклон відхил απορρ odbi zavrn atmes noraid keeld reddet`,
    inside: "拒否 拒绝 拒絕 거부 거절 رفض דחה",
    exact: `opt out|opt out of all|disable all|desactivar todo|desactivar todas|tout désactiver
        |alle deaktivieren|disattiva tutto`,
});
const SAVE = lexicon({
    stems: `save confirm guardar guarda salvar salva gravar speicher bestätig enregistr valider conferma
        opslaan bevestig gem gemme lagre spara bekræft bekreft bekräft tallenna vahvista zapisz potwierd
        uložit uložiť potvrd mentés salvea сохран запаз збере αποθήκ spremi shrani išsaugo saglabā
        salvesta kaydet`,
    inside: "保存 저장 حفظ שמור",
});
// A price or a subscription beside the accept button: the person's own answer.
const PAY = lexicon({
    stems: "subscri suscri abonn abbon assin prenumer bezahl betaal betal zahl paga pay purchase werbefrei",
    words: "abo abos pur premium paid buy kaufen acheter comprar",
});
const PRICE = /[€$£¥]\s?\d|\d\s?(?:[€$£¥]|eur\b|usd\b)/;

// Whole texts that hold an accepting word and do not accept everything.
const SELECTED = lexicon({exact: `accept selected|accept selected cookies|accept selection
    |accept my choices|allow selected|allow selected cookies|allow selection|aceptar selección
    |aceptar la selección|aceptar seleccionadas|aceptar las seleccionadas|permitir la selección
    |permitir selección|accepter la sélection|autoriser la sélection|auswahl erlauben
    |auswahl akzeptieren|auswahl zulassen|ausgewählte akzeptieren|ausgewählte cookies akzeptieren
    |accetta selezionati|accetta selezione|accetta la selezione|consenti selezione
    |consenti la selezione|selectie toestaan|selectie accepteren|geselecteerde toestaan
    |tillad valgte|accepter valgte|tillat valgte|godta valgte|tillat utvalg|tillat utvalgte
    |tillåt valda|tillåt val|tillåt urval|acceptera valda|salli valinta|hyväksy valitut
    |zezwól na wybór|akceptuj wybrane|povolit výběr|přijmout vybrané|povoliť výber
    |permitir seleção|permitir a seleção|aceitar seleção|aceitar selecionados`}).exact;
const NECESSARY = lexicon({exact: `accept necessary|accept necessary cookies|accept only necessary
    |accept only necessary cookies|accept necessary only|accept necessary cookies only
    |accept essential|accept essential only|accept only essential|accept essential cookies
    |accept essential cookies only|accept only essential cookies|only accept essential cookies
    |allow necessary cookies only|allow only necessary cookies|allow essential cookies only
    |allow only essential cookies|only allow essential cookies|use necessary cookies only
    |necessary cookies only|necessary only|only necessary|only necessary cookies|essential only
    |essential cookies only|only essential|only essential cookies|required only
    |required cookies only|strictly necessary only|strictly necessary cookies only
    |continue without accepting|continue without agreeing|continue without consent|do not accept
    |i do not accept|don't accept|do not agree|i do not agree|don't agree|do not consent
    |i do not consent|do not allow|don't allow|aceptar solo necesarias|aceptar solo las necesarias
    |aceptar sólo las necesarias|aceptar solo las cookies necesarias|aceptar solo cookies necesarias
    |aceptar necesarias|solo necesarias|solo las necesarias|solo cookies necesarias
    |permitir solo necesarias|continuar sin aceptar|no aceptar|no acepto|no consentir
    |continuer sans accepter|ne pas accepter|je n'accepte pas|accepter uniquement les cookies nécessaires
    |accepter les cookies nécessaires|uniquement les cookies nécessaires|nur notwendige
    |nur notwendige cookies|nur notwendige akzeptieren|nur notwendige cookies akzeptieren
    |nur notwendige cookies zulassen|nur notwendige erlauben|nur erforderliche
    |nur erforderliche cookies|nur erforderliche akzeptieren|nur erforderliche cookies akzeptieren
    |nur essenzielle|nur essenzielle cookies|nur essenzielle cookies akzeptieren
    |weiter ohne einwilligung|ohne einwilligung fortfahren|ohne zustimmung fortfahren
    |nicht zustimmen|nicht akzeptieren|continua senza accettare|non accetto|non accettare
    |accetta solo necessari|accetta solo i necessari|accetta solo i cookie necessari
    |solo cookie necessari|usa solo i cookie necessari|solo necessari|continuar sem aceitar
    |não aceitar|não aceito|aceitar apenas necessários|aceitar apenas os necessários
    |apenas necessários|apenas cookies necessários|alleen noodzakelijk|alleen noodzakelijke cookies
    |alleen noodzakelijke cookies accepteren|accepteer alleen noodzakelijke cookies
    |doorgaan zonder te accepteren|niet akkoord|niet accepteren|kun nødvendige|kun nødvendige cookies
    |accepter kun nødvendige|accepter kun nødvendige cookies|tillad kun nødvendige
    |tillad kun nødvendige cookies|godta kun nødvendige|tillat kun nødvendige|endast nödvändiga
    |endast nödvändiga cookies|acceptera endast nödvändiga|acceptera endast nödvändiga cookies
    |tillåt endast nödvändiga cookies|vain välttämättömät|hyväksy vain välttämättömät
    |salli vain välttämättömät|tylko niezbędne|akceptuj tylko niezbędne|pouze nezbytné
    |přijmout pouze nezbytné|povolit pouze nezbytné`}).exact;

// Ids, names and classes, for a control whose words are in no list.
const MARK_ACCEPT = ["accept", "agree", "allow", "akzept", "acept"];
const MARK_REJECT = ["reject", "refus", "declin", "deny", "disagree", "rechaz"];
// Beside an accepting mark, these say it is not the whole yes; "all" and "non" undo that.
const MARK_PART = /^(?:necessary|essential|required|selected|selection|without|not|dont)$/;
const MARK_WHOLE = /^(?:all|non)$/;
// A switch that stays on and is no consent.
const NEEDED = /\b(?:strictly necessary|necessary|essential|required|necesarias?|obligatorias?|notwendige?|erforderliche?|essenzielle?|necessaires?|necessari|noodzakelijke?|nødvendige?|nodvandiga|necessarios)\b/;
const UNNEEDED = /\b(?:non|not|no|nicht|ikke|inte|niet|pas|nao)\b/;

const TEXT_MAX = 300;
const CONTROL = "button,a,label,input,[role=button],[role=link],[role=switch],[role=checkbox]";

function says(text, {stems, words, inside, exact}) {
    if (exact.has(text) || inside.some((part) => text.includes(part))) return true;
    return text.split(/[^\p{L}\p{N}]+/u)
        .some((word) => word && (words.has(word) || stems.some((stem) => word.startsWith(stem))));
}

const attribute = (el, name) => (el.getAttribute ? el.getAttribute(name) : null) ?? "";

// The control a click on `el` lands in, `el` first: its words count too.
function landed(el) {
    const control = el.closest ? el.closest(CONTROL) : null;
    return control && control !== el ? [el, control] : [el];
}

function namesOf(el) {
    const names = landed(el).flatMap((part) => {
        const pressed = /^(?:button|submit|reset)$/i.test(part.type ?? "") && part.matches?.("input");
        const by = attribute(part, "aria-labelledby").split(/\s+/).filter(Boolean)
            .map((id) => part.ownerDocument?.getElementById?.(id)?.textContent);
        return [
            part.textContent, pressed ? part.value : "", attribute(part, "aria-label"),
            attribute(part, "title"), attribute(part, "alt"), ...by,
            ...Array.from(part.labels ?? [], (label) => label.textContent),
        ];
    });
    return [...new Set(names.map((name) => plain(String(name ?? "").slice(0, TEXT_MAX))))].filter(Boolean);
}

function marked(el, stems) {
    return landed(el).some((part) => {
        const values = ["id", "name", "data-testid", "data-action", "data-role"].map((name) => attribute(part, name));
        return [...values, ...attribute(part, "class").split(/\s+/)].some((value) => {
            const tokens = value.replace(/([a-z])([A-Z])/g, "$1 $2").toLowerCase().split(/[^a-z]+/);
            const hit = tokens.some((token) => token !== "allowed" && stems.some((stem) => token.startsWith(stem)));
            const part = tokens.some((token) => MARK_PART.test(token)) &&
                !tokens.some((token) => MARK_WHOLE.test(token));
            return hit && (stems === MARK_REJECT || !part);
        });
    });
}

// "pay", "accept", "reject", "save" or "other". Doubt reads as accepting.
function reads(el) {
    const names = namesOf(el);
    if (names.some((name) => PRICE.test(name) || says(name, PAY))) return "pay";
    const open = names.filter((name) => !NECESSARY.has(name) && !SELECTED.has(name));
    if (open.some((name) => says(name, ACCEPT))) return "accept";
    if (names.some((name) => SELECTED.has(name))) return "save";
    if (names.some((name) => NECESSARY.has(name))) return "reject";
    if (marked(el, MARK_ACCEPT)) return "accept";
    if (names.some((name) => says(name, REJECT))) return "reject";
    if (names.some((name) => says(name, SAVE))) return "save";
    return marked(el, MARK_REJECT) ? "reject" : "other";
}

// The switch a click on `el` turns, or null.
function switchOf(el) {
    const is = (node) => node && (node.matches?.("input[type=checkbox],[role=switch],[role=checkbox]") ||
        /^(?:true|false|mixed)$/.test(attribute(node, "aria-checked")));
    if (is(el)) return el;
    const label = el.closest?.("label");
    if (is(label?.control)) return label.control;
    const around = el.closest?.("[role=switch],[role=checkbox]");
    return around ?? null;
}

// "on", "off" or null when it does not say.
function stateOf(control) {
    if (control.matches?.("input")) return control.checked || control.indeterminate ? "on" : "off";
    const said = attribute(control, "aria-checked");
    if (said) return said === "false" ? "off" : "on";
    return null;
}

function visible(el) {
    return el.offsetHeight !== 0;
}

// The notice a control belongs to: its outermost dialog, else the whole
// branch of the page it sits in, so no switch of it is missed.
function noticeOf(el) {
    const dialog = "dialog,[role=dialog],[role=alertdialog],[aria-modal=true]";
    let found = el.closest(dialog);
    while (found?.parentElement?.closest(dialog)) found = found.parentElement.closest(dialog);
    if (found) return found;
    let top = el;
    while (top.parentElement && top.parentElement !== document.body) top = top.parentElement;
    return top.parentElement ? top : el.getRootNode();
}

// How the switches of a notice stand: any optional one on, and how many read
// off. `unread` counts those that say nothing.
function switchesOf(notice) {
    const count = {on: 0, off: 0, unread: 0};
    const all = notice.querySelectorAll(
        "input[type=checkbox],input[type=radio],[role=switch],[role=checkbox],[aria-checked]");
    for (const control of all) {
        if (control.matches("input[type=radio],[role=radio]")) {
            const chosen = control.checked || attribute(control, "aria-checked") === "true";
            if (chosen && reads(control) === "accept") count.on++;
            continue;
        }
        const state = stateOf(control);
        const fixed = control.disabled === true || attribute(control, "aria-disabled") === "true";
        if (state === "on") {
            const needed = namesOf(control).some((name) => name.length <= 60 && NEEDED.test(name) && !UNNEEDED.test(name));
            if (!fixed && !needed) count.on++;
        } else if (!fixed) {
            count[state ?? "unread"]++;
        }
    }
    return count;
}

// What to do with a click the rules want: "press", "leave" (a pay wall) or
// "refuse". `saving` is a click of the rules' save step; `answers` are the
// switches the rules turned in this run ("off", "on", "unread" or "unsure").
function judge(el, {saving = false, answers = []} = {}) {
    const turned = switchOf(el);
    // Only a switch that reads on is clicked, whatever it is called: that
    // click can only turn it off.
    if (turned) return stateOf(turned) === "on" ? "press" : "refuse";
    const meaning = reads(el);
    if (meaning === "pay") return "leave";
    if (meaning === "accept") return "refuse";
    if (leavesPage(el)) return "refuse";
    if (meaning === "reject") return "press";
    if (meaning !== "save" && !saving) return "press";
    const {on, off, unread} = switchesOf(noticeOf(el));
    const bad = on > 0 || unread > 0 || answers.some((answer) => answer === "on" || answer === "unread");
    return !bad && (off > 0 || answers.includes("off")) ? "press" : "refuse";
}

// Whether a click would take the person to another page.
function leavesPage(el) {
    const link = el.closest?.("a[href]");
    if (!link || !/^https?:$/.test(link.protocol ?? "")) return false;
    const bare = (address) => String(address).split("#")[0];
    return bare(link.href) !== bare(location.href);
}
