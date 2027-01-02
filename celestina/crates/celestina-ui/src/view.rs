//! Views: what a product hands the tree, rebuilt from its state on every
//! change and matched against the live nodes by key.
#![forbid(unsafe_code)]

use std::borrow::Cow;

use celestina_paint::{Color, IconKey, PixmapId, Rect, Role, ShapePath, TextStyle};
use taffy::{
    prelude::{auto, fr, length, minmax, repeat},
    AlignItems, Dimension, Display, FlexDirection, FlexWrap, GridTemplateComponent, JustifyContent,
    LengthPercentage, LengthPercentageAuto, Position, RepetitionCount,
};

use crate::{
    editor::{EditorId, EditorStyle},
    field::FieldId,
    highlight::Plate,
    key::Key,
    pointer::PointerSpec,
    slider::Slider,
};

/// The text a node carries for the host to show on hover or focus (an icon
/// control's name, its reason when switched off, its shortcut). The toolkit
/// holds no product words: the product passes them in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabelText(Cow<'static, str>, bool);

impl LabelText {
    /// The label sits to the right of the node, not under it.
    pub fn beside(mut self) -> LabelText {
        self.1 = true;
        self
    }

    /// Whether the label sits to the right of the node.
    pub fn is_beside(&self) -> bool {
        self.1
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&'static str> for LabelText {
    fn from(text: &'static str) -> LabelText {
        LabelText(Cow::Borrowed(text), false)
    }
}

impl From<String> for LabelText {
    fn from(text: String) -> LabelText {
        LabelText(Cow::Owned(text), false)
    }
}

/// How a `Text` takes a width other than its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextFit {
    /// As wide as the text, or wrapped at the view's `max_width`; its box
    /// does not shrink below it. Forced narrower, one line ends in an
    /// ellipsis.
    #[default]
    Natural,
    /// Wrapped at the width the layout gives, down to the longest word; past
    /// `max_lines` the last line ends in an ellipsis.
    Wrap { max_lines: Option<u16> },
    /// A file name under its tile: wrapped with its lines centred, and past
    /// `max_lines` cut in the middle, keeping the extension.
    WrapMiddle { max_lines: u16 },
    /// One line cut at its end, down to no width.
    End,
    /// One line cut in its middle (paths, file names), down to no width.
    Middle,
}

/// What a node draws.
#[derive(Clone, Debug, PartialEq)]
pub enum ViewKind {
    /// A rounded box: the Haze material when `haze`, then `fill` (an
    /// interactive box lifts it on hover and press).
    Box {
        fill: Option<Role>,
        /// An outline drawn inside the box after the fill.
        stroke: Option<Role>,
        /// The outline's width in logical px (1.0 unless [`View::stroke_width`]
        /// sets another).
        stroke_width: f32,
        haze: bool,
        radius: f32,
    },
    /// A run of text, no wider than `max_width` logical px when given (a
    /// `Natural` one wraps there), fitted to its box as `fit` says. What names
    /// the node reads `text`, never the cut.
    Text {
        text: String,
        style: TextStyle,
        max_width: Option<f32>,
        fit: TextFit,
    },
    /// An icon fitted in a `size` square; semantic icons take `tint`.
    Icon {
        key: IconKey,
        tint: Option<Role>,
        size: f32,
    },
    /// An uploaded pixmap stretched over the node at `alpha`.
    Image { id: PixmapId, alpha: f32 },
    /// An uploaded picture of `size` px covering the node from its top left
    /// corner, cut to the node's rect rounded by `radius`
    /// (`Painter::picture`). It measures nothing: the view sizes the node.
    Picture {
        id: PixmapId,
        size: (u32, u32),
        radius: f32,
    },
    /// A linear gradient over the node's rect, its corners rounded by
    /// `radius`: each stop is an offset along `axis` (0..=1, in order), a
    /// role and the share of that role's alpha it keeps. At most eight stops
    /// are drawn; fewer than two paint nothing. It measures nothing: the view
    /// sizes the node.
    Shade {
        axis: ShadeAxis,
        stops: Vec<(f32, Role, f32)>,
        radius: f32,
    },
    /// A single-line text field. Its text, cursor and selection live in the
    /// node's [`crate::Field`] (read through `Tree::field`), which a view
    /// never describes: it survives every update that keeps the node's key
    /// and `id`, and starts empty when either changes. `placeholder` shows
    /// in the faint text role while the field is empty; `style` sets the
    /// text, whose colour is the style's role.
    Field {
        id: FieldId,
        placeholder: String,
        style: TextStyle,
    },
    /// A multi-line editor. Its text, cursor, selection, colours and
    /// scrolling live in the node's [`crate::TextEditor`] (`Tree::editor`),
    /// which survives every update that keeps the node's key and `id`. It
    /// measures nothing: the view sizes the node.
    Editor { id: EditorId, style: EditorStyle },
    /// A horizontal slider at the level its [`Slider`] carries
    /// (`crate::slider`); `Tree::slider` reads the level it shows.
    Slider(Slider),
    /// Three layers of waves in the node's rect, in `shape`. While `playing`
    /// they move (`Tree::ambient_wait`) at their full height; else they rest
    /// where they were, low. It measures nothing: the view sizes the node.
    Waves { playing: bool, shape: WaveShape },
    /// One line of `text` that, wider than the node, runs to the left while
    /// `playing` and starts over when it stops or changes; under reduced
    /// motion it is cut with an ellipsis instead. It measures nothing: the
    /// view sizes the node.
    Marquee {
        text: String,
        style: TextStyle,
        playing: bool,
    },
    /// A list of shapes painted in order over the node's rect, each in its
    /// own ink: what a view draws itself, such as a glyph whose lines move or
    /// a control whose states are its own. The tree adds nothing: an
    /// interactive one gets no pointer lift and no hairline, and nothing in
    /// it animates (the view is rebuilt with the shapes of each frame).
    /// `radius` rounds its focus ring. It measures nothing: the view sizes
    /// the node.
    Draw { parts: Vec<DrawPart>, radius: f32 },
    /// A node that paints nothing and hands the product its pointer as
    /// [`crate::UiEvent::Pointer`] (`crate::pointer`); its interactive
    /// children take their own hits. It measures nothing: the view sizes the
    /// node.
    PointerArea(PointerSpec),
    /// A node that paints nothing and takes the pointer, wheel and keys
    /// raw: the host hands them to the app (`Tree::raw_area_at`,
    /// `Tree::focused_raw_area`) instead of mapping them to controls. Its
    /// children (a picture) lay out as a row's.
    RawArea,
}

/// One shape of a [`ViewKind::Draw`] and the ink it is painted in.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawPart {
    pub shape: DrawShape,
    pub ink: Ink,
}

/// What a [`DrawPart`] paints, in logical px from the node's top left
/// corner.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawShape {
    /// A filled rounded rect.
    Fill { rect: Rect, radius: f32 },
    /// A rounded outline `width` wide, wholly inside `rect`.
    Edge { rect: Rect, radius: f32, width: f32 },
    /// `path` stroked `width` wide, centred on it, with round caps and round
    /// joins (`Painter::stroke_path`).
    Line { path: ShapePath, width: f32 },
    /// `path` filled with the part's ink, non-zero; a sub-path left open is
    /// closed by a straight line (`Painter::fill_path`): a graph's area.
    Area { path: ShapePath },
    /// `path` filled even-odd with the part's ink: a sub-path inside another
    /// is a hole whichever way it runs.
    EvenOdd { path: ShapePath },
    /// `path` filled with a vertical gradient, the part's ink at `y0` and
    /// `bottom` at `y1` (the end colours hold past them), even-odd when
    /// `even_odd`. A sub-path left open is closed.
    Gradient {
        path: ShapePath,
        y0: f32,
        y1: f32,
        bottom: Ink,
        even_odd: bool,
    },
    /// The whole node filled, its corners rounded by `radius`: the plate of
    /// a control as wide as its content.
    Plate { radius: f32 },
    /// A rounded outline `width` wide just inside the whole node.
    Rim { radius: f32, width: f32 },
}

/// The colour of a [`DrawPart`]: `role`, mixed `mix` of the way (0..=1)
/// towards `toward`, at `alpha` (0..=1) of the alpha that mix has. Roles are
/// resolved when the part is painted, so they follow the theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    /// A colour that is no theme's: when set, the roles and the mix are
    /// ignored and only `alpha` applies (a folder's own tone).
    pub literal: Option<Color>,
    pub role: Role,
    pub toward: Role,
    pub mix: f32,
    pub alpha: f32,
}

impl Ink {
    /// `role` as it is.
    pub fn of(role: Role) -> Ink {
        Ink {
            literal: None,
            role,
            toward: role,
            mix: 0.0,
            alpha: 1.0,
        }
    }

    /// `from` mixed `mix` of the way towards `to`; clamped to 0..=1, NaN
    /// being none of the way.
    pub fn mixed(from: Role, to: Role, mix: f32) -> Ink {
        Ink {
            literal: None,
            role: from,
            toward: to,
            mix: unit(mix),
            alpha: 1.0,
        }
    }

    /// `color` as it is, in every theme.
    pub fn literal(color: Color) -> Ink {
        Ink {
            literal: Some(color),
            ..Ink::of(Role::TextHi)
        }
    }

    /// The same ink at `alpha` of its own alpha; clamped to 0..=1, NaN being
    /// fully transparent.
    pub fn alpha(mut self, alpha: f32) -> Ink {
        self.alpha = unit(alpha);
        self
    }
}

/// Clamps to 0..=1, NaN being 0.
pub(crate) fn unit(v: f32) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, 1.0)
    }
}

/// The line a [`ViewKind::Shade`] runs along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadeAxis {
    /// From the top edge to the bottom one.
    Down,
    /// From the left edge to the right one.
    Right,
    /// Towards the bottom right at 135 degrees, as a CSS gradient of that
    /// angle: the corners are its two ends.
    Diagonal,
}

/// What [`ViewKind::Waves`] draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WaveShape {
    /// Waves up to `amplitude` px high along the bottom edge, between 8 % and
    /// 92 % of the width, over a 1 px line.
    Band { amplitude: f32 },
    /// A read-only progress bar: the waves from the left edge to the position
    /// at `fraction` (0..=1) of the width, over the track left to play, under
    /// the line played and the position's mark.
    Progress { fraction: f32 },
}

/// Where a box puts its children across its main axis ([`View::align`]); in
/// a grid, up and down their cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    /// Children with no size of their own take the whole room.
    Stretch,
}

/// Where a box puts its children along its main axis ([`View::justify`]); in
/// a grid, its columns across the box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Justify {
    Start,
    Center,
    End,
    /// The free room goes between the children, none at the edges.
    Between,
}

/// One column of a grid ([`View::columns`]), logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Track {
    Px(f32),
    /// As wide as its widest content.
    Auto,
    /// A share of the room the other tracks leave, in proportion to the
    /// number, however wide its content is.
    Share(f32),
    /// As many equal columns of at least `min` as fit the grid's width, which
    /// must be definite. CSS allows it beside [`Track::Px`] tracks only.
    Fill {
        min: f32,
    },
}

impl Track {
    fn component(self) -> GridTemplateComponent<String> {
        match self {
            Track::Px(px) => GridTemplateComponent::Single(length(px)),
            Track::Auto => GridTemplateComponent::Single(auto()),
            Track::Share(share) => GridTemplateComponent::Single(minmax(length(0.0), fr(share))),
            // A track of no width would repeat without end.
            Track::Fill { min } => repeat(
                RepetitionCount::AutoFill,
                vec![minmax(length(min.max(1.0)), fr(1.0))],
            ),
        }
    }
}

/// One keyed node of a view and its children, in paint order (the last
/// child on top).
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub key: Key,
    pub kind: ViewKind,
    pub style: taffy::Style,
    /// Hit-tested: hover, press, click and scroll.
    pub interactive: bool,
    /// In the Tab order; Enter and Space activate it.
    pub focusable: bool,
    /// Hit-tested for hover only: never pressed, focused, activated or
    /// scrolled ([`View::hover_only`]).
    pub hover_only: bool,
    /// What the host shows for the node on hover or focus ([`View::label`]).
    pub label: Option<LabelText>,
    /// For a `Box`: its subtree is clipped to its rounded rect.
    pub clip: bool,
    /// The node is the content of a scrolled body, its parent the window:
    /// how much of it is hidden above and below, in px
    /// ([`View::scroll_edges`]).
    pub scroll_edges: Option<(f32, f32)>,
    /// 0..=1, multiplied into the subtree; changes fade linearly.
    pub opacity: f32,
    /// Degrees clockwise about the node's centre, drawn over its whole
    /// subtree; a change turns on the open spring (the theme's slow step
    /// with the overshoot easing), or at once under reduced motion.
    pub rotation: f32,
    /// The scale the node and its subtree are drawn at about its centre, 1.0
    /// being none; a change runs on the open spring as a turn does, or at
    /// once under reduced motion ([`View::zoom`]).
    pub zoom: f32,
    /// Drawn at its new place at once when a reconciliation moves it;
    /// ancestors' slides still carry it. Meant for a node with nothing
    /// inside it: under a sliding ancestor, what it holds would be carried
    /// twice.
    pub still: bool,
    /// Slides to where a reconciliation moves it even on a tree that swaps
    /// by fading ([`View::slides`]).
    pub slides: bool,
    /// Still, and its whole subtree jumps with it: a child slides only by
    /// how far it moved inside this node ([`View::carries`]).
    pub carries: bool,
    /// A box that blurs the window drawn behind it ([`View::frosted`]).
    pub frosted: bool,
    /// A frosted box drawn as liquid glass ([`View::liquid`]).
    pub liquid: bool,
    /// Painted on a surface of its own ([`View::own_surface`]).
    pub own_surface: bool,
    /// When a reconciliation shrinks it, it is drawn from its old height to
    /// its new one on the slide's clock ([`View::eases_height`]).
    pub eases_height: bool,
    /// How far beyond the node the outer edge of its focus ring sits, logical
    /// px; 0.0 draws the ring inside the node ([`View::ring_outside`]).
    pub ring_outset: f32,
    /// While the node has the focus, its ring is drawn around the shown node
    /// keyed this instead of around itself ([`View::ring_on`]).
    pub ring_on: Option<Key>,
    /// Enters at its full opacity and, when removed, leaves with no exit
    /// fade ([`View::at_once`]). A change of opacity while it stays still
    /// fades, and under a parent that fades it fades with it.
    pub at_once: bool,
    /// Fades in on a tree that swaps by fading even when nothing leaves as
    /// it enters ([`View::fades_in`]).
    pub fades_in: bool,
    /// A change of [`View::opacity`] on a live node takes effect at once
    /// instead of fading ([`View::opacity_now`]).
    pub opacity_now: bool,
    /// The blur its subtree is painted through, sigma in logical px, set at
    /// once and kept: no swap blurs or sharpens it ([`View::blur_now`]).
    pub blur_now: Option<f32>,
    /// What an interactive box is to the pointer, which picks the roles its
    /// hover and press lift to ([`View::plate`]).
    pub plate: Plate,
    /// A card or sidebar: the host reports its rect to the compositor as a
    /// plate ([`View::glass_plate`]).
    pub glass_plate: bool,
    /// A glass piece of its own, exactly as laid out ([`View::tile`]).
    pub tile: Option<Tile>,
    pub children: Vec<View>,
}

/// A glass piece drawn where its node is laid out ([`crate::PieceOut`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tile {
    /// Written straight on what lies behind, no glass.
    Bare,
    /// A tile with its content.
    Plain { radius: f32 },
    /// A round bubble; its [`crate::BUBBLE_WRAP`] child shows only under the pointer.
    Bubble,
    /// A standing level of `percent`, taking input through the node keyed `slider` and, over its
    /// glyph, the one keyed `mute`.
    Level {
        percent: u8,
        slider: Key,
        mute: Key,
        muted: bool,
    },
}

impl View {
    /// Makes the node a [`Tile`].
    #[must_use]
    pub fn tile(mut self, tile: Tile) -> View {
        self.tile = Some(tile);
        self
    }

    /// A node of `kind` with the default (flex row) style, opaque, neither
    /// interactive nor focusable, with no children.
    pub fn new(key: Key, kind: ViewKind) -> View {
        View {
            key,
            kind,
            style: taffy::Style::default(),
            interactive: false,
            focusable: false,
            hover_only: false,
            label: None,
            clip: false,
            scroll_edges: None,
            opacity: 1.0,
            rotation: 0.0,
            zoom: 1.0,
            still: false,
            slides: false,
            carries: false,
            frosted: false,
            liquid: false,
            own_surface: false,
            eases_height: false,
            ring_outset: 0.0,
            ring_on: None,
            at_once: false,
            fades_in: false,
            opacity_now: false,
            blur_now: None,
            plate: Plate::Control,
            glass_plate: false,
            tile: None,
            children: Vec::new(),
        }
    }

    /// A `Box`'s fill; other kinds are left alone.
    pub fn fill(mut self, role: Role) -> View {
        if let ViewKind::Box { fill, .. } = &mut self.kind {
            *fill = Some(role);
        }
        self
    }

    /// A `Box`'s outline, drawn inside its rect after the fill (one px unless
    /// [`View::stroke_width`] says otherwise); other kinds are left alone.
    pub fn stroke(mut self, role: Role) -> View {
        if let ViewKind::Box { stroke, .. } = &mut self.kind {
            *stroke = Some(role);
        }
        self
    }

    /// A `Box`'s outline width in logical px. A width that is not finite or
    /// not above zero leaves the box alone; other kinds are left alone too.
    pub fn stroke_width(mut self, width: f32) -> View {
        if !(width.is_finite() && width > 0.0) {
            return self;
        }
        if let ViewKind::Box { stroke_width, .. } = &mut self.kind {
            *stroke_width = width;
        }
        self
    }

    /// A `Box` drawn in the Haze material with corner `radius`.
    pub fn haze(mut self, radius: f32) -> View {
        if let ViewKind::Box {
            haze, radius: r, ..
        } = &mut self.kind
        {
            *haze = true;
            *r = radius;
        }
        self
    }

    /// A `Box`'s corner radius (fill, clip and focus ring), or a `Draw`'s
    /// (its focus ring).
    pub fn radius(mut self, radius: f32) -> View {
        if let ViewKind::Box { radius: r, .. } | ViewKind::Draw { radius: r, .. } = &mut self.kind {
            *r = radius;
        }
        self
    }

    /// A semantic icon's tint.
    pub fn tint(mut self, role: Role) -> View {
        if let ViewKind::Icon { tint, .. } = &mut self.kind {
            *tint = Some(role);
        }
        self
    }

    /// Wraps a `Text` at the width the layout gives it.
    pub fn wrap(self) -> View {
        self.fit(TextFit::Wrap { max_lines: None })
    }

    /// Wraps a `Text` into at most `n` lines, the last ending in an ellipsis
    /// when there is more.
    pub fn wrap_lines(self, n: u16) -> View {
        self.fit(TextFit::Wrap { max_lines: Some(n) })
    }

    /// Wraps a `Text` into at most `n` centred lines, cut in the middle when
    /// there is more ([`TextFit::WrapMiddle`]).
    pub fn wrap_lines_middle(self, n: u16) -> View {
        self.fit(TextFit::WrapMiddle { max_lines: n })
    }

    /// Cuts a one-line `Text` at its end to the width the layout gives it.
    pub fn elide(self) -> View {
        self.fit(TextFit::End)
    }

    /// Cuts a one-line `Text` in its middle, keeping both ends.
    pub fn elide_middle(self) -> View {
        self.fit(TextFit::Middle)
    }

    fn fit(mut self, to: TextFit) -> View {
        if let ViewKind::Text { text, fit, .. } = &mut self.kind {
            *fit = to;
            // A one-line cut has no second line to give a break.
            if matches!(to, TextFit::End | TextFit::Middle) && text.contains(['\n', '\r']) {
                *text = text.replace("\r\n", " ").replace(['\n', '\r'], " ");
            }
        }
        self
    }

    /// The wrap width of a `Text`; one that wraps or elides to its box goes
    /// no wider.
    pub fn max_width(mut self, w: f32) -> View {
        if let ViewKind::Text { max_width, .. } = &mut self.kind {
            *max_width = Some(w);
        }
        self
    }

    pub fn size(self, w: f32, h: f32) -> View {
        self.width(w).height(h)
    }

    pub fn width(mut self, w: f32) -> View {
        self.style.size.width = Dimension::length(w);
        self
    }

    pub fn height(mut self, h: f32) -> View {
        self.style.size.height = Dimension::length(h);
        self
    }

    /// The same padding on every side.
    pub fn padding(self, p: f32) -> View {
        self.padding_xy(p, p)
    }

    /// `x` left and right, `y` top and bottom.
    pub fn padding_xy(mut self, x: f32, y: f32) -> View {
        let (x, y) = (LengthPercentage::length(x), LengthPercentage::length(y));
        self.style.padding = taffy::Rect {
            left: x,
            right: x,
            top: y,
            bottom: y,
        };
        self
    }

    /// `top` above, `x` left and right, `bottom` below.
    pub fn padding_sides(mut self, top: f32, x: f32, bottom: f32) -> View {
        let x = LengthPercentage::length(x);
        self.style.padding = taffy::Rect {
            left: x,
            right: x,
            top: LengthPercentage::length(top),
            bottom: LengthPercentage::length(bottom),
        };
        self
    }

    /// The space between children, both ways.
    pub fn gap(mut self, g: f32) -> View {
        self.style.gap = length(g);
        self
    }

    pub fn align(mut self, a: Align) -> View {
        self.style.align_items = match a {
            Align::Start => AlignItems::START,
            Align::Center => AlignItems::CENTER,
            Align::End => AlignItems::END,
            Align::Stretch => AlignItems::STRETCH,
        };
        self
    }

    pub fn justify(mut self, j: Justify) -> View {
        self.style.justify_content = match j {
            Justify::Start => JustifyContent::START,
            Justify::Center => JustifyContent::CENTER,
            Justify::End => JustifyContent::END,
            Justify::Between => JustifyContent::SPACE_BETWEEN,
        };
        self
    }

    /// Children that do not fit go on to another line. Not [`View::wrap`],
    /// which wraps a text.
    pub fn wrap_items(mut self) -> View {
        self.style.flex_wrap = FlexWrap::Wrap;
        self
    }

    /// The narrowest the layout may make the node; 0.0 lets it go below what
    /// it holds.
    pub fn min_width(mut self, px: f32) -> View {
        self.style.min_size.width = LengthPercentageAuto::length(px);
        self
    }

    pub fn margin(mut self, t: f32, r: f32, b: f32, l: f32) -> View {
        self.style.margin = taffy::Rect {
            left: LengthPercentageAuto::length(l),
            right: LengthPercentageAuto::length(r),
            top: LengthPercentageAuto::length(t),
            bottom: LengthPercentageAuto::length(b),
        };
        self
    }

    /// How much of a shortage of room the node takes: 1.0 unless set, 0.0 to
    /// keep its size.
    pub fn shrink(mut self, factor: f32) -> View {
        self.style.flex_shrink = factor;
        self
    }

    /// A [`grid`]'s columns; rows are added as the children need them.
    pub fn columns(mut self, tracks: &[Track]) -> View {
        self.style.grid_template_columns = tracks.iter().map(|t| t.component()).collect();
        self
    }

    /// As tall as its row, whatever the row centres: a field fills its box,
    /// so the pointer finds it anywhere in it.
    pub fn stretched(mut self) -> View {
        self.style.align_self = Some(taffy::AlignSelf::STRETCH);
        self
    }

    /// Takes the free space along the parent's main axis.
    pub fn grow(mut self) -> View {
        self.style.flex_grow = 1.0;
        self
    }

    pub fn interactive(mut self) -> View {
        self.interactive = true;
        self
    }

    pub fn focusable(mut self) -> View {
        self.focusable = true;
        self
    }

    /// The node answers hover (the hit test reports it as hovered) and
    /// nothing else: no press, no focus, no activation, no scroll. A switched
    /// off control uses it so its label can still show. An interactive node
    /// inside it keeps taking presses.
    pub fn hover_only(mut self) -> View {
        self.hover_only = true;
        self
    }

    /// Attaches the text the host shows for the node ([`Tree::label_of`]).
    pub fn label(mut self, text: impl Into<LabelText>) -> View {
        self.label = Some(text.into());
        self
    }

    pub fn clip(mut self) -> View {
        self.clip = true;
        self
    }

    /// Marks the node as the content of a scrolled body. The window it
    /// scrolls in is the node itself when it clips, else its parent. `above`
    /// and `below` are the px of content
    /// hidden past each end. It is painted with the person's soft edge
    /// there.
    pub fn scroll_edges(mut self, above: f32, below: f32) -> View {
        let px = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        self.scroll_edges = Some((px(above), px(below)));
        self
    }

    /// Turns the node by `degrees` clockwise about its centre (a non-finite
    /// angle is none).
    pub fn rotate(mut self, degrees: f32) -> View {
        self.rotation = if degrees.is_finite() { degrees } else { 0.0 };
        self
    }

    /// Draws the node at `scale` about its centre, on top of the press
    /// recoil. A scale that is not finite or is below zero is none (1.0).
    pub fn zoom(mut self, scale: f32) -> View {
        self.zoom = if scale.is_finite() && scale >= 0.0 {
            scale
        } else {
            1.0
        };
        self
    }

    /// The node jumps to the place a reconciliation moves it to instead of
    /// sliding there ([`View::still`]); a size that changes at once, such as
    /// a meter's fill, then never floats away from its floor.
    pub fn still(mut self) -> View {
        self.still = true;
        self
    }

    /// On a tree that swaps by fading, where nothing else slides, the node
    /// slides to the place a reconciliation moves it to over the normal
    /// step on the One UI curve (a step under reduced motion): a selection
    /// marker travelling to the row chosen. One that enters under another
    /// parent as one of the same key leaves in the same apply slides on
    /// from where that one was, its size easing from that one's too; with
    /// [`View::at_once`] neither fades, so one plate seems to travel.
    pub fn slides(mut self) -> View {
        self.slides = true;
        self
    }

    /// Still ([`View::still`]) with everything inside it: a scroll's content
    /// moved by a new offset is drawn there at once, and only a child that
    /// moved inside it slides. Without it every row of a fast scroll would
    /// lag behind the content and leave the viewport blank.
    pub fn carries(mut self) -> View {
        self.still = true;
        self.carries = true;
        self
    }

    /// Marks a `Box` as a plate of the window: where the compositor blurs
    /// strongly behind it ([`crate::Tree::plates`]). It draws a card's fill
    /// and hairline, which the host's theme turns into the plate's edge.
    pub fn glass_plate(mut self) -> View {
        self.glass_plate = true;
        self
    }

    /// A box over the window's own content that shows it blurred behind its
    /// fill, as the compositor blurs what lies under a popup: a card that
    /// opens inside the window. Its clip is its rounded rect.
    pub fn frosted(mut self) -> View {
        self.frosted = true;
        self
    }

    /// A box of liquid glass over content inside the window (a photograph,
    /// a film): [`View::frosted`] with the liquid's recipe instead of a
    /// fill (`Painter::liquid_glass`), and ink on what it holds. Give it a
    /// radius and no fill.
    pub fn liquid(mut self) -> View {
        self.liquid = true;
        self.frosted()
    }

    /// The node and what is in it stay in this tree (layout, keys, focus,
    /// pointer) but a window host paints them on a popup of the window, so
    /// the compositor makes the glass behind them ([`crate::OwnSurface`]):
    /// with [`View::haze`] the card is the liquid of a menu, and its
    /// [`View::glass_plate`]s are the compositor's plates. Where no popup
    /// holds it (under an open dialog, on a layer) it is painted in place,
    /// [`View::frosted`].
    pub fn own_surface(mut self) -> View {
        self.own_surface = true;
        self.frosted()
    }

    /// The liquid glass of anything that floats over the window's own
    /// content (a capsule, a pill, a card): [`View::frosted`] with its tint
    /// and hairline, so what lies under it never reads through its words.
    pub fn floating_glass(self, radius: f32) -> View {
        self.fill(Role::GlassTint)
            .stroke(Role::HairlineFloating)
            .radius(radius)
            .frosted()
    }

    /// When a reconciliation shrinks the node, its fill and clip are drawn
    /// from the old height to the new one on the slide's clock, so a card
    /// or a scroll area that loses a row shrinks with the rows that slide
    /// up instead of cutting them at once. A node that grows is drawn at
    /// its new height at once, so nothing new shows outside its fill.
    /// Layout, hit-test and its children take the new height at once.
    pub fn eases_height(mut self) -> View {
        self.eases_height = true;
        self
    }

    /// The node's focus ring goes around it, its outer edge `outset` px
    /// beyond: for a node whose content reaches its edges. The room between it
    /// and its neighbours is the caller's to leave. An outset that is not
    /// finite or not above zero is ignored.
    pub fn ring_outside(mut self, outset: f32) -> View {
        if outset.is_finite() && outset > 0.0 {
            self.ring_outset = outset;
        }
        self
    }

    /// While the node has the focus, its ring goes around the shown node
    /// keyed `key` instead of around itself, and nowhere while no such node
    /// is shown: a list that takes the focus for its rows rings the row its
    /// cursor is on, not the whole list.
    pub fn ring_on(mut self, key: Key) -> View {
        self.ring_on = Some(key);
        self
    }

    /// The kind of plate the node is ([`Plate`]): a bar piece or a list or
    /// menu row lifts to its own hover and pressed roles instead of the
    /// control's.
    pub fn plate(mut self, plate: Plate) -> View {
        self.plate = plate;
        self
    }

    /// The node appears and disappears with no fade ([`View::at_once`]):
    /// for what replaces something drawn in the same place, such as a
    /// picture over its placeholder.
    pub fn at_once(mut self) -> View {
        self.at_once = true;
        self
    }

    /// On a tree that swaps by fading, what enters while nothing leaves
    /// appears at once: a window opening with its content, a row added, a
    /// field shown. This node fades in all the same: a card that opens over
    /// the content, as a menu does.
    pub fn fades_in(mut self) -> View {
        self.fades_in = true;
        self
    }

    /// Clamped to 0..=1; NaN is fully transparent.
    pub fn opacity(mut self, o: f32) -> View {
        self.opacity = if o.is_nan() { 0.0 } else { o.clamp(0.0, 1.0) };
        self
    }

    /// [`View::opacity`], reached at once when the live node had another:
    /// for an opacity the app moves itself every frame (its own glide), which
    /// the tree's fade would only trail.
    pub fn opacity_now(self, o: f32) -> View {
        let mut view = self.opacity(o);
        view.opacity_now = true;
        view
    }

    /// Paints the node's subtree through a blur of `px` (sigma, logical px;
    /// negative and NaN are none), reached at once: for a blur the app moves
    /// itself every frame, as [`View::opacity_now`] for an opacity. The
    /// swap neither blurs nor sharpens such a node, entering or leaving.
    pub fn blur_now(mut self, px: f32) -> View {
        self.blur_now = Some(if px.is_nan() { 0.0 } else { px.max(0.0) });
        self
    }

    pub fn child(mut self, child: View) -> View {
        self.children.push(child);
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = View>) -> View {
        self.children.extend(children);
        self
    }

    /// Out of the flow, at (`x`, `y`) from the parent's padding box (the
    /// parent is the containing block when it is positioned, or the root).
    pub fn absolute(mut self, x: f32, y: f32) -> View {
        self.style.position = Position::Absolute;
        self.style.inset.left = LengthPercentageAuto::length(x);
        self.style.inset.top = LengthPercentageAuto::length(y);
        self
    }

    /// Left out of layout, paint, hit-test and the Tab order while
    /// `hidden`; the node keeps its state.
    pub fn hidden(mut self, hidden: bool) -> View {
        if hidden {
            self.style.display = Display::None;
        }
        self
    }
}

fn flex_box(key: Key, direction: FlexDirection) -> View {
    let mut v = View::new(
        key,
        ViewKind::Box {
            fill: None,
            stroke: None,
            stroke_width: crate::paint::STROKE_WIDTH,
            haze: false,
            radius: 0.0,
        },
    );
    v.style.display = Display::Flex;
    v.style.flex_direction = direction;
    v
}

/// A box laying its children out top to bottom.
pub fn col(key: Key) -> View {
    flex_box(key, FlexDirection::Column)
}

/// A box laying its children out left to right.
pub fn row(key: Key) -> View {
    flex_box(key, FlexDirection::Row)
}

/// A box laying its children out in the cells of [`View::columns`].
pub fn grid(key: Key) -> View {
    let mut v = flex_box(key, FlexDirection::Row);
    v.style.display = Display::Grid;
    v
}

/// An empty node that takes the free room, pushing what follows it to the
/// end.
pub fn spacer(key: Key) -> View {
    row(key).grow()
}

pub fn text(key: Key, s: &str, style: TextStyle) -> View {
    View::new(
        key,
        ViewKind::Text {
            text: s.to_owned(),
            style,
            max_width: None,
            fit: TextFit::Natural,
        },
    )
}

/// A text field named `id` by the product, showing `placeholder` while it is
/// empty. Interactive and focusable: a press focuses it and places the
/// cursor; Escape, Enter and the up and down arrows pass through it. Size it
/// with `.width(w)`; its height is one line of `style`.
pub fn field(key: Key, id: FieldId, placeholder: &str, style: TextStyle) -> View {
    View::new(
        key,
        ViewKind::Field {
            id,
            placeholder: placeholder.to_owned(),
            style,
        },
    )
    .interactive()
    .focusable()
}

/// A multi-line editor named `id` by the product, set in `style`.
/// Interactive, focusable and clipped: a press focuses it and places the
/// cursor; Escape, Ctrl+Tab and the product's shortcuts pass through it.
/// Size it with `.grow()` or `.size(w, h)`.
pub fn editor(key: Key, id: EditorId, style: EditorStyle) -> View {
    View::new(key, ViewKind::Editor { id, style })
        .interactive()
        .focusable()
        .clip()
}

/// A slider showing `slider`: interactive and focusable unless it is
/// disabled. Size it with `.width(w)` (or `.grow()`); its height is the
/// theme's handle plus the focus ring's room on both sides.
pub fn slider(key: Key, slider: Slider) -> View {
    let mut v = View::new(key, ViewKind::Slider(slider));
    v.interactive = slider.enabled();
    v.focusable = slider.enabled();
    v
}

/// Waves of `shape`, moving while `playing`; size the node with `.size(w, h)`.
pub fn waves(key: Key, playing: bool, shape: WaveShape) -> View {
    View::new(key, ViewKind::Waves { playing, shape })
}

/// A line of `text` in `style` that runs while `playing` when it is wider than
/// the node; size the node with `.size(w, h)`. The caller passes one line:
/// line breaks are not removed.
pub fn marquee(key: Key, text: &str, style: TextStyle, playing: bool) -> View {
    View::new(
        key,
        ViewKind::Marquee {
            text: text.to_owned(),
            style,
            playing,
        },
    )
}

/// A semantic (Lucide) icon from `celestina-style/icons`, `size` square.
pub fn icon(key: Key, name: &'static str, size: f32) -> View {
    View::new(
        key,
        ViewKind::Icon {
            key: IconKey::Semantic(name),
            tint: None,
            size,
        },
    )
    .size(size, size)
}

/// An uploaded pixmap at `alpha`; size it with `.size(w, h)`.
pub fn image(key: Key, id: PixmapId, alpha: f32) -> View {
    View::new(key, ViewKind::Image { id, alpha })
}

/// A gradient of `stops` along `axis`, its corners rounded by `radius`
/// ([`ViewKind::Shade`]); size the node with `.size(w, h)`.
pub fn shade(key: Key, axis: ShadeAxis, stops: Vec<(f32, Role, f32)>, radius: f32) -> View {
    View::new(
        key,
        ViewKind::Shade {
            axis,
            stops,
            radius,
        },
    )
}

/// `parts` painted in order over the node ([`ViewKind::Draw`]); size the
/// node with `.size(w, h)`, and round its focus ring with `.radius(r)`.
/// A drawing does not clip what it holds: `.clip()` works on a box.
pub fn draw(key: Key, parts: Vec<DrawPart>) -> View {
    View::new(key, ViewKind::Draw { parts, radius: 0.0 })
}

/// A pointer area asking `spec` of the pointer ([`ViewKind::PointerArea`]):
/// interactive, and focusable when `spec` says. Size it with `.size(w, h)`
/// or `.grow()`; its children lay out as a row's.
pub fn pointer_area(key: Key, spec: PointerSpec) -> View {
    let focusable = spec.focusable;
    let mut v = View::new(key, ViewKind::PointerArea(spec)).interactive();
    v.focusable = focusable;
    v
}

/// A raw input area ([`ViewKind::RawArea`]): interactive and focusable, so a
/// press gives it the keyboard. Size it with `.size(w, h)` or `.grow()`.
pub fn raw_area(key: Key) -> View {
    let mut v = View::new(key, ViewKind::RawArea).interactive();
    v.focusable = true;
    v
}

/// An uploaded picture of `size` px covering the node, its corners rounded
/// by `radius`; size the node with `.size(w, h)`.
pub fn picture(key: Key, id: PixmapId, size: (u32, u32), radius: f32) -> View {
    View::new(key, ViewKind::Picture { id, size, radius })
}

#[cfg(test)]
mod tests {
    use celestina_paint::{Role, TextStyle, Weight};
    use taffy::{
        Dimension, Display, FlexDirection, LengthPercentage, LengthPercentageAuto, Position,
    };

    use super::*;

    fn body() -> TextStyle {
        TextStyle {
            size: 13.0,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextHi,
        }
    }

    #[test]
    fn col_and_row_are_plain_flex_boxes() {
        let c = col(Key::named("c"));
        assert_eq!(c.style.display, Display::Flex);
        assert_eq!(c.style.flex_direction, FlexDirection::Column);
        assert_eq!(
            c.kind,
            ViewKind::Box {
                fill: None,
                stroke: None,
                stroke_width: 1.0,
                haze: false,
                radius: 0.0
            }
        );
        assert!(!c.interactive && !c.focusable && !c.clip);
        assert_eq!(c.opacity, 1.0);
        let r = row(Key::named("r"));
        assert_eq!(r.style.flex_direction, FlexDirection::Row);
        assert_eq!(r.key, Key::named("r"));
    }

    #[test]
    fn builders_set_box_paint_and_flags() {
        let v = col(Key::named("c"))
            .fill(Role::Card)
            .haze(20.0)
            .interactive()
            .focusable()
            .clip()
            .opacity(0.5);
        assert_eq!(
            v.kind,
            ViewKind::Box {
                fill: Some(Role::Card),
                stroke: None,
                stroke_width: 1.0,
                haze: true,
                radius: 20.0
            }
        );
        assert!(v.interactive && v.focusable && v.clip);
        assert_eq!(v.opacity, 0.5);
        let v = col(Key::named("c")).radius(8.0);
        assert!(matches!(v.kind, ViewKind::Box { radius, haze: false, .. } if radius == 8.0));
        // Opacity is clamped to 0..=1; NaN is fully transparent.
        assert_eq!(col(Key::named("c")).opacity(3.0).opacity, 1.0);
        assert_eq!(col(Key::named("c")).opacity(f32::NAN).opacity, 0.0);
    }

    #[test]
    fn a_box_stroke_is_kept_and_other_kinds_ignore_it() {
        let v = col(Key::named("c")).fill(Role::Card).stroke(Role::Divider);
        assert_eq!(
            v.kind,
            ViewKind::Box {
                fill: Some(Role::Card),
                stroke: Some(Role::Divider),
                stroke_width: 1.0,
                haze: false,
                radius: 0.0
            }
        );
        let icon = icon(Key::named("i"), "bell", 16.0);
        assert_eq!(icon.clone().stroke(Role::Divider), icon);
        let t = text(Key::named("t"), "x", body());
        assert_eq!(t.clone().stroke(Role::Divider), t);
    }

    #[test]
    fn a_box_strokes_one_px_unless_told() {
        let v = row(Key::named("k")).stroke(Role::Accent);
        assert!(matches!(v.kind, ViewKind::Box { stroke_width, .. } if stroke_width == 1.0));
        let wide = row(Key::named("k")).stroke(Role::Accent).stroke_width(1.5);
        assert!(matches!(wide.kind, ViewKind::Box { stroke_width, .. } if stroke_width == 1.5));
        for bad in [0.0, -1.0, f32::NAN] {
            let v = row(Key::named("k")).stroke(Role::Accent).stroke_width(bad);
            assert!(matches!(v.kind, ViewKind::Box { stroke_width, .. } if stroke_width == 1.0));
        }
        let t = text(Key::named("t"), "x", body());
        assert_eq!(t.clone().stroke_width(2.0), t);
    }

    #[test]
    fn a_focus_ring_stays_inside_unless_sent_outside() {
        let v = row(Key::named("k"));
        assert_eq!(v.ring_outset, 0.0);
        assert_eq!(v.clone().ring_outside(4.0).ring_outset, 4.0);
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(v.clone().ring_outside(bad).ring_outset, 0.0, "{bad}");
        }
    }

    #[test]
    fn builders_set_the_layout_style() {
        let v = row(Key::named("r"))
            .size(10.0, 20.0)
            .padding(4.0)
            .gap(8.0)
            .grow();
        assert_eq!(v.style.size.width, Dimension::length(10.0));
        assert_eq!(v.style.size.height, Dimension::length(20.0));
        assert_eq!(v.style.padding.left, LengthPercentage::length(4.0));
        assert_eq!(v.style.padding.bottom, LengthPercentage::length(4.0));
        assert_eq!(v.style.gap.width, LengthPercentage::length(8.0));
        assert_eq!(v.style.flex_grow, 1.0);
        let v = row(Key::named("r"))
            .padding_xy(12.0, 6.0)
            .width(5.0)
            .height(7.0);
        assert_eq!(v.style.padding.left, LengthPercentage::length(12.0));
        assert_eq!(v.style.padding.top, LengthPercentage::length(6.0));
        assert_eq!(v.style.size.width, Dimension::length(5.0));
        assert_eq!(v.style.size.height, Dimension::length(7.0));
        let v = row(Key::named("r")).absolute(3.0, 4.0);
        assert_eq!(v.style.position, Position::Absolute);
        assert_eq!(v.style.inset.left, LengthPercentageAuto::length(3.0));
        assert_eq!(v.style.inset.top, LengthPercentageAuto::length(4.0));
        assert_eq!(
            row(Key::named("r")).hidden(true).style.display,
            Display::None
        );
        assert_eq!(
            row(Key::named("r")).hidden(false).style.display,
            Display::Flex
        );
    }

    #[test]
    fn a_draw_node_keeps_its_parts_and_takes_a_radius() {
        let part = DrawPart {
            shape: DrawShape::Fill {
                rect: celestina_paint::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 4.0,
                    h: 4.0,
                },
                radius: 2.0,
            },
            ink: Ink::of(Role::Accent),
        };
        let v = draw(Key::named("d"), vec![part.clone()]).radius(6.0);
        assert_eq!(
            v.kind,
            ViewKind::Draw {
                parts: vec![part],
                radius: 6.0
            }
        );
        assert!(!v.interactive && !v.focusable);
        // Box-only builders leave it alone.
        assert_eq!(
            v.clone().fill(Role::Card).stroke(Role::Divider).kind,
            v.kind
        );
    }

    #[test]
    fn an_ink_is_a_role_a_mix_and_an_alpha_within_bounds() {
        let plain = Ink::of(Role::TextHi);
        assert_eq!((plain.role, plain.toward), (Role::TextHi, Role::TextHi));
        assert_eq!((plain.mix, plain.alpha), (0.0, 1.0));
        let mixed = Ink::mixed(Role::TextHi, Role::AccentLink, 0.25).alpha(0.5);
        assert_eq!((mixed.role, mixed.toward), (Role::TextHi, Role::AccentLink));
        assert_eq!((mixed.mix, mixed.alpha), (0.25, 0.5));
        assert_eq!(Ink::mixed(Role::TextHi, Role::Accent, 3.0).mix, 1.0);
        assert_eq!(Ink::mixed(Role::TextHi, Role::Accent, f32::NAN).mix, 0.0);
        assert_eq!(plain.alpha(-1.0).alpha, 0.0);
        assert_eq!(plain.alpha(f32::NAN).alpha, 0.0);
    }

    #[test]
    fn children_keep_their_order() {
        let v = col(Key::named("c"))
            .child(row(Key::indexed("r", 0)))
            .children([row(Key::indexed("r", 1)), row(Key::indexed("r", 2))]);
        let keys: Vec<Key> = v.children.iter().map(|c| c.key).collect();
        assert_eq!(
            keys,
            vec![
                Key::indexed("r", 0),
                Key::indexed("r", 1),
                Key::indexed("r", 2)
            ]
        );
    }

    #[test]
    fn a_field_is_an_interactive_focusable_leaf() {
        let f = field(Key::named("f"), FieldId(7), "Buscar", body());
        assert!(f.interactive && f.focusable);
        assert_eq!(
            f.kind,
            ViewKind::Field {
                id: FieldId(7),
                placeholder: "Buscar".into(),
                style: body()
            }
        );
        // Box-only builders leave it alone.
        assert_eq!(f.clone().fill(Role::Card).kind, f.kind);
    }

    #[test]
    fn a_slider_is_interactive_and_focusable_unless_disabled() {
        let s = slider(Key::named("s"), Slider::new(30).with_step(5));
        assert!(s.interactive && s.focusable);
        assert_eq!(s.kind, ViewKind::Slider(Slider::new(30).with_step(5)));
        let off = slider(Key::named("s"), Slider::new(30).with_enabled(false));
        assert!(!off.interactive && !off.focusable);
        // Box-only builders leave it alone.
        assert_eq!(s.clone().fill(Role::Card).radius(4.0).kind, s.kind);
    }

    #[test]
    fn text_and_icon_leaves() {
        let t = text(Key::named("t"), "Isla", body()).max_width(100.0);
        assert_eq!(
            t.kind,
            ViewKind::Text {
                text: "Isla".into(),
                style: body(),
                max_width: Some(100.0),
                fit: TextFit::Natural,
            }
        );
        let i = icon(Key::named("i"), "bell", 16.0).tint(Role::TextLo);
        assert_eq!(
            i.kind,
            ViewKind::Icon {
                key: IconKey::Semantic("bell"),
                tint: Some(Role::TextLo),
                size: 16.0
            }
        );
        assert_eq!(i.style.size.width, Dimension::length(16.0));
        assert_eq!(i.style.size.height, Dimension::length(16.0));
        // Box-only builders leave other kinds alone.
        assert_eq!(t.clone().fill(Role::Card).kind, t.kind);
    }
}
