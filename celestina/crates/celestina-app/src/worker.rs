//! Workers: the host-free part is in `celestina-app-kit`; this crate's
//! `Sender` posts through it.

pub use celestina_app_kit::worker::*;

impl<M: Send + 'static> Poster<M> for crate::Sender<M> {
    fn post(&self, message: M) -> bool {
        self.send(message).is_ok()
    }
}
