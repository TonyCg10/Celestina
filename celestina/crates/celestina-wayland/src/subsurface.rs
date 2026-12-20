//! Plates: empty child surfaces below a surface, each with its own blur
//! region; the rect diff, the order of the requests and the protocol objects.
#![forbid(unsafe_code)]

use smithay_client_toolkit::{
    compositor::{CompositorState, SurfaceData},
    dispatch2::Dispatch2,
    globals::GlobalData,
    shm::{raw::RawPool, Shm},
    subcompositor::{SubcompositorState, SubsurfaceData},
};
use wayland_client::{
    globals::GlobalList,
    protocol::{
        wl_buffer::WlBuffer,
        wl_shm::{self, WlShm},
        wl_subcompositor::WlSubcompositor,
        wl_subsurface::WlSubsurface,
        wl_surface::WlSurface,
    },
    Connection, Dispatch, Proxy, QueueHandle,
};
use wayland_protocols::{
    ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
    wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
};

use crate::{
    blur::{build_region, rounded_rects, Blur, BlurSurface},
    geometry::{to_pixel_rects, PixelRect, Rect},
    surface::NoEvents,
};

/// A plate: where it is on its parent (logical px, surface
/// local) and its corner radius.
///
/// The blur region of the child covers its whole area, rounded by `radius`
/// as bands of whole pixels; the compositor's own plate radius clips the
/// edge finer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassRect {
    pub rect: Rect,
    pub radius: f32,
}

/// What a child has on the compositor, in whole pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Applied {
    rect: PixelRect,
    radius: i32,
}

/// One request on one child. A plan never carries a request on the parent:
/// the frame's swap commits it after the whole plan, and the children are
/// synchronized, so everything below applies together with that commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    /// The subsurface, stacked below its parent, with the empty buffer, the
    /// viewport, an empty input region and the blur object.
    Create {
        index: usize,
    },
    Position {
        index: usize,
        x: i32,
        y: i32,
    },
    Destination {
        index: usize,
        w: i32,
        h: i32,
    },
    Region {
        index: usize,
        w: i32,
        h: i32,
        radius: i32,
    },
    /// The child's own commit: its state waits for the parent's.
    Commit {
        index: usize,
    },
    Destroy {
        index: usize,
    },
}

/// The children the compositor has, to diff the wanted ones against.
#[derive(Debug, Default)]
pub(crate) struct GlassCache {
    applied: Vec<Applied>,
}

impl GlassCache {
    /// The requests that bring the children from what they are to `plates`,
    /// none when nothing changed in whole pixels: the surplus children go
    /// first (last first), then each wanted child in order, `Create`,
    /// `Position`, `Destination`, `Region`, `Commit` (each only when it
    /// changed; `Commit` only after a change of the child's own state, a
    /// move needs none).
    pub(crate) fn plan(&mut self, plates: &[GlassRect]) -> Vec<Op> {
        let mut ops = Vec::new();
        let wanted = normalize(plates);
        let have = &mut self.applied;
        for index in (wanted.len()..have.len()).rev() {
            ops.push(Op::Destroy { index });
        }
        have.truncate(wanted.len());
        for (index, new) in wanted.into_iter().enumerate() {
            let old = have.get(index).copied();
            let created = old.is_none();
            if created {
                ops.push(Op::Create { index });
            }
            let r = new.rect;
            if old.is_none_or(|o| (o.rect.x, o.rect.y) != (r.x, r.y)) {
                ops.push(Op::Position {
                    index,
                    x: r.x,
                    y: r.y,
                });
            }
            let resized = old.is_none_or(|o| (o.rect.w, o.rect.h) != (r.w, r.h));
            if resized {
                ops.push(Op::Destination {
                    index,
                    w: r.w,
                    h: r.h,
                });
            }
            if resized || old.is_none_or(|o| o.radius != new.radius) {
                ops.push(Op::Region {
                    index,
                    w: r.w,
                    h: r.h,
                    radius: new.radius,
                });
                ops.push(Op::Commit { index });
            }
            if created {
                have.push(new);
            } else {
                have[index] = new;
            }
        }
        ops
    }
}

/// Wanted rectangles in whole pixels (outwards, as the regions are); an
/// empty one has no child. The radius is rounded and cut to half the
/// shorter side.
fn normalize(wanted: &[GlassRect]) -> Vec<Applied> {
    wanted
        .iter()
        .filter_map(|g| {
            let rect = *to_pixel_rects(&[g.rect]).first()?;
            let radius = (g.radius.round().max(0.0) as i32).min(rect.w.min(rect.h) / 2);
            Some(Applied { rect, radius })
        })
        .collect()
}

/// The 1×1 buffer, the child factory and the global state shared by every
/// surface; empty when the compositor lacks what plates need.
pub(crate) struct GlassEnv {
    ready: Option<Ready>,
}

struct Ready {
    subcompositor: SubcompositorState,
    viewporter: WpViewporter,
    /// Transparent `ARGB8888`, attached to every child.
    buffer: WlBuffer,
}

/// User data of `wl_shm` and of the shared buffer: their events (the formats
/// of `wl_shm`, the release of a buffer that is never reused) mean nothing here.
pub(crate) struct GlassData;

impl<D> Dispatch2<WlShm, D> for GlassData {
    fn event(&self, _: &mut D, _: &WlShm, _: wl_shm::Event, _: &Connection, _: &QueueHandle<D>) {}
}

impl<D> Dispatch2<WlBuffer, D> for GlassData {
    fn event(
        &self,
        _: &mut D,
        _: &WlBuffer,
        _: <WlBuffer as Proxy>::Event,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
    }
}

impl GlassEnv {
    /// Binds `wl_subcompositor` and `wl_shm` and makes the shared buffer.
    /// Without either, or without blur, there are no plates.
    pub(crate) fn bind<D>(
        globals: &GlobalList,
        qh: &QueueHandle<D>,
        compositor: &CompositorState,
        viewporter: &WpViewporter,
        blur_available: bool,
    ) -> Self
    where
        D: Dispatch<WlSubcompositor, GlobalData, D>
            + Dispatch<WlShm, GlassData>
            + Dispatch<WlBuffer, GlassData>
            + 'static,
    {
        if !blur_available {
            return Self { ready: None };
        }
        let ready = Self::try_bind(globals, qh, compositor, viewporter);
        if let Err(why) = &ready {
            tracing::info!(%why, "no plates");
        }
        Self { ready: ready.ok() }
    }

    fn try_bind<D>(
        globals: &GlobalList,
        qh: &QueueHandle<D>,
        compositor: &CompositorState,
        viewporter: &WpViewporter,
    ) -> Result<Ready, String>
    where
        D: Dispatch<WlSubcompositor, GlobalData, D>
            + Dispatch<WlShm, GlassData>
            + Dispatch<WlBuffer, GlassData>
            + 'static,
    {
        let subcompositor =
            SubcompositorState::bind(compositor.wl_compositor().clone(), globals, qh)
                .map_err(|e| format!("wl_subcompositor: {e}"))?;
        let wl_shm = globals
            .bind::<WlShm, _, _>(qh, 1..=1, GlassData)
            .map_err(|e| format!("wl_shm: {e}"))?;
        let mut pool =
            RawPool::new(4, &Shm::from(wl_shm)).map_err(|e| format!("the buffer's pool: {e}"))?;
        // A fresh memory file is zero: one transparent pixel. The compositor
        // keeps the buffer after the pool is gone.
        let buffer = pool.create_buffer(0, 1, 1, 4, wl_shm::Format::Argb8888, GlassData, qh);
        Ok(Ready {
            subcompositor,
            viewporter: viewporter.clone(),
            buffer,
        })
    }

    /// Whether plates work: the globals are there and the
    /// compositor blurs.
    pub(crate) fn available(&self) -> bool {
        self.ready.is_some()
    }

    pub(crate) fn shutdown(&mut self) {
        if let Some(ready) = self.ready.take() {
            ready.buffer.destroy();
        }
    }
}

/// One child: the subsurface, its viewport and its blur object.
struct Child {
    surface: WlSurface,
    sub: WlSubsurface,
    viewport: WpViewport,
    blur: Option<BlurSurface>,
}

impl Drop for Child {
    /// Effect and viewport first, then the role, then the surface.
    fn drop(&mut self) {
        self.blur = None;
        self.viewport.destroy();
        self.sub.destroy();
        self.surface.destroy();
    }
}

/// The plates of one surface: what the shell wants, what is
/// applied and the children.
#[derive(Default)]
pub(crate) struct GlassSet {
    wanted: Vec<GlassRect>,
    dirty: bool,
    cache: GlassCache,
    children: Vec<Option<Child>>,
}

impl GlassSet {
    /// What the next frame applies. Equal to the last wish sends nothing.
    pub(crate) fn set(&mut self, rects: &[GlassRect]) {
        if self.wanted.as_slice() != rects {
            self.wanted = rects.to_vec();
            self.dirty = true;
        }
    }

    /// Sends the requests for what changed since the last frame, right
    /// before that frame's swap commits the parent. Without plates support
    /// (or with `no_blur`) the wish is kept and nothing is sent.
    pub(crate) fn apply<D>(
        &mut self,
        env: &GlassEnv,
        parent: &WlSurface,
        blur: &Blur,
        compositor: &CompositorState,
        no_blur: bool,
        qh: &QueueHandle<D>,
    ) where
        D: Dispatch<WlSurface, SurfaceData<()>>
            + Dispatch<WlSubsurface, SubsurfaceData>
            + Dispatch<WpViewport, NoEvents>
            + Dispatch<ExtBackgroundEffectSurfaceV1, GlobalData>
            + 'static,
    {
        let Some(ready) = env.ready.as_ref().filter(|_| !no_blur) else {
            return;
        };
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        let ops = self.cache.plan(&self.wanted);
        for op in ops {
            self.run(op, ready, parent, blur, compositor, qh);
        }
    }

    fn run<D>(
        &mut self,
        op: Op,
        ready: &Ready,
        parent: &WlSurface,
        blur: &Blur,
        compositor: &CompositorState,
        qh: &QueueHandle<D>,
    ) where
        D: Dispatch<WlSurface, SurfaceData<()>>
            + Dispatch<WlSubsurface, SubsurfaceData>
            + Dispatch<WpViewport, NoEvents>
            + Dispatch<ExtBackgroundEffectSurfaceV1, GlobalData>
            + 'static,
    {
        match op {
            Op::Create { index } => {
                let child = create(ready, parent, blur, compositor, qh);
                debug_assert_eq!(self.children.len(), index);
                self.children.push(child);
            }
            Op::Destroy { index } => self.children.truncate(index),
            Op::Position { index, x, y } => {
                if let Some(child) = self.child(index) {
                    child.sub.set_position(x, y);
                }
            }
            Op::Destination { index, w, h } => {
                if let Some(child) = self.child(index) {
                    child.viewport.set_destination(w, h);
                }
            }
            Op::Region {
                index,
                w,
                h,
                radius,
            } => {
                let Some(child) = self.child(index) else {
                    return;
                };
                match build_region(compositor, &rounded_rects(w, h, radius)) {
                    Ok(region) => {
                        if let Some(blur) = &child.blur {
                            blur.set_blur_region(Some(&region));
                        }
                    }
                    Err(err) => tracing::error!(%err, "cannot build a plate's blur region"),
                }
            }
            Op::Commit { index } => {
                if let Some(child) = self.child(index) {
                    child.surface.commit();
                }
            }
        }
    }

    fn child(&self, index: usize) -> Option<&Child> {
        self.children.get(index)?.as_ref()
    }

    /// Destroys every child, before the parent surface goes.
    pub(crate) fn clear(&mut self) {
        self.children.clear();
        self.cache = GlassCache::default();
        self.dirty = false;
    }
}

/// A child placed below its parent, with its buffer, viewport, empty input region and blur
/// object; `None` (logged) when the blur object cannot be made, which leaves
/// the index taken so the plan's indices stay true.
fn create<D>(
    ready: &Ready,
    parent: &WlSurface,
    blur: &Blur,
    compositor: &CompositorState,
    qh: &QueueHandle<D>,
) -> Option<Child>
where
    D: Dispatch<WlSurface, SurfaceData<()>>
        + Dispatch<WlSubsurface, SubsurfaceData>
        + Dispatch<WpViewport, NoEvents>
        + Dispatch<ExtBackgroundEffectSurfaceV1, GlobalData>
        + 'static,
{
    let (sub, surface) = ready.subcompositor.create_subsurface(parent.clone(), qh);
    sub.place_below(parent);
    sub.set_sync();
    let viewport = ready.viewporter.get_viewport(&surface, qh, NoEvents);
    let effect = blur.surface(&surface, qh);
    let child = Child {
        surface,
        sub,
        viewport,
        blur: effect,
    };
    if child.blur.is_none() {
        tracing::error!("cannot make a plate's blur object");
        return None;
    }
    // A child that took input would swallow the parent's.
    match build_region(compositor, &[]) {
        Ok(region) => child.surface.set_input_region(Some(region.wl_region())),
        Err(err) => tracing::error!(%err, "cannot build a plate's input region"),
    }
    child.surface.attach(Some(&ready.buffer), 0, 0);
    child.surface.damage_buffer(0, 0, 1, 1);
    Some(child)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(x: f32, y: f32, w: f32, h: f32, radius: f32) -> GlassRect {
        GlassRect {
            rect: Rect { x, y, w, h },
            radius,
        }
    }

    #[test]
    fn a_new_child_is_made_then_placed_sized_given_a_region_and_committed() {
        let mut cache = GlassCache::default();
        let ops = cache.plan(&[g(12.0, 48.0, 200.0, 300.0, 20.0)]);
        assert_eq!(
            ops,
            vec![
                Op::Create { index: 0 },
                Op::Position {
                    index: 0,
                    x: 12,
                    y: 48
                },
                Op::Destination {
                    index: 0,
                    w: 200,
                    h: 300
                },
                Op::Region {
                    index: 0,
                    w: 200,
                    h: 300,
                    radius: 20
                },
                Op::Commit { index: 0 },
            ]
        );
    }

    #[test]
    fn each_child_is_created_first_and_its_commit_comes_last() {
        let mut cache = GlassCache::default();
        let plates = [g(0.0, 0.0, 50.0, 50.0, 8.0), g(60.0, 0.0, 50.0, 50.0, 8.0)];
        let ops = cache.plan(&plates);
        for index in [0, 1] {
            let mine: Vec<&Op> = ops.iter().filter(|op| op_child(op) == index).collect();
            assert!(matches!(mine.first(), Some(Op::Create { .. })));
            assert!(matches!(mine.last(), Some(Op::Commit { .. })));
            let at = |f: fn(&Op) -> bool| mine.iter().position(|op| f(op)).expect("op present");
            let pos = at(|op| matches!(op, Op::Position { .. }));
            let dest = at(|op| matches!(op, Op::Destination { .. }));
            let region = at(|op| matches!(op, Op::Region { .. }));
            assert!(pos < dest && dest < region);
        }
        assert_eq!(ops.len(), 10);
    }

    fn op_child(op: &Op) -> usize {
        match *op {
            Op::Create { index }
            | Op::Position { index, .. }
            | Op::Destination { index, .. }
            | Op::Region { index, .. }
            | Op::Commit { index }
            | Op::Destroy { index } => index,
        }
    }

    #[test]
    fn the_same_rects_send_nothing() {
        let mut cache = GlassCache::default();
        let plates = [g(12.0, 48.0, 200.0, 300.0, 20.0)];
        assert!(!cache.plan(&plates).is_empty());
        assert!(cache.plan(&plates).is_empty());
        // A sub-pixel change that lands on the same pixels is not a change.
        let near = [g(12.2, 48.0, 199.8, 300.0, 20.2)];
        assert!(cache.plan(&near).is_empty());
    }

    #[test]
    fn a_move_sends_the_position_only() {
        let mut cache = GlassCache::default();
        cache.plan(&[g(0.0, 0.0, 100.0, 100.0, 20.0)]);
        let ops = cache.plan(&[g(5.0, 7.0, 100.0, 100.0, 20.0)]);
        assert_eq!(
            ops,
            vec![Op::Position {
                index: 0,
                x: 5,
                y: 7
            }]
        );
    }

    #[test]
    fn a_resize_or_a_new_radius_sends_the_region_and_the_commit() {
        let mut cache = GlassCache::default();
        cache.plan(&[g(0.0, 0.0, 100.0, 100.0, 20.0)]);
        let ops = cache.plan(&[g(0.0, 0.0, 120.0, 100.0, 20.0)]);
        assert_eq!(
            ops,
            vec![
                Op::Destination {
                    index: 0,
                    w: 120,
                    h: 100
                },
                Op::Region {
                    index: 0,
                    w: 120,
                    h: 100,
                    radius: 20
                },
                Op::Commit { index: 0 },
            ]
        );
        let ops = cache.plan(&[g(0.0, 0.0, 120.0, 100.0, 12.0)]);
        assert_eq!(
            ops,
            vec![
                Op::Region {
                    index: 0,
                    w: 120,
                    h: 100,
                    radius: 12
                },
                Op::Commit { index: 0 },
            ]
        );
    }

    #[test]
    fn surplus_children_are_destroyed_last_first_and_the_rest_are_reused() {
        let mut cache = GlassCache::default();
        let three = [
            g(0.0, 0.0, 10.0, 10.0, 0.0),
            g(20.0, 0.0, 10.0, 10.0, 0.0),
            g(40.0, 0.0, 10.0, 10.0, 0.0),
        ];
        cache.plan(&three);
        let ops = cache.plan(&three[..1]);
        assert_eq!(
            ops,
            vec![Op::Destroy { index: 2 }, Op::Destroy { index: 1 },]
        );
        let ops = cache.plan(&[]);
        assert_eq!(ops, vec![Op::Destroy { index: 0 }]);
        assert!(cache.plan(&[]).is_empty());
    }

    #[test]
    fn empty_rects_have_no_child_and_the_indices_close_up() {
        let mut cache = GlassCache::default();
        let ops = cache.plan(&[g(0.0, 0.0, 0.0, 10.0, 4.0), g(5.0, 5.0, 30.0, 30.0, 4.0)]);
        assert_eq!(ops.first(), Some(&Op::Create { index: 0 }));
        assert_eq!(ops.len(), 5);
    }

    #[test]
    fn the_radius_is_rounded_and_cut_to_half_the_shorter_side() {
        let mut cache = GlassCache::default();
        let ops = cache.plan(&[g(0.0, 0.0, 40.0, 20.0, 99.0)]);
        assert!(ops.contains(&Op::Region {
            index: 0,
            w: 40,
            h: 20,
            radius: 10
        }));
        let ops = cache.plan(&[g(0.0, 0.0, 40.0, 20.0, f32::NAN)]);
        assert!(ops.contains(&Op::Region {
            index: 0,
            w: 40,
            h: 20,
            radius: 0
        }));
    }
}
