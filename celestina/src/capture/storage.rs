//! A frame's own shm storage: an anonymous memory file, the pool over it and
//! the one buffer, shared by the overview's output capture and the mini
//! mission control's window capture.
//!
//! The file is sized by the shell itself, after the compositor's announced
//! size has passed [`super::check_buffer`], and is read back with positioned
//! reads, never mapped: no `unsafe`, and a compositor that truncates the file
//! produces a short read (an error) rather than a fault.

use std::fs::File;
use std::io;
use std::os::fd::AsFd;

use celestina_shell::thumbnail::PixelFormat;
use rustix::fs::{memfd_create, MemfdFlags};
use wayland_client::protocol::{wl_buffer, wl_shm, wl_shm_pool};
use wayland_client::{Dispatch, QueueHandle};

use super::BufferSpec;

/// The frame's own storage: a memory file, the pool over it, the buffer.
pub(super) struct Storage {
    /// The memory file the compositor copies into; read with positioned
    /// reads.
    pub(super) file: File,
    pool: wl_shm_pool::WlShmPool,
    pub(super) buffer: wl_buffer::WlBuffer,
}

impl Storage {
    /// A memory file of `spec`'s size, a pool over it and one buffer of
    /// `spec`'s geometry, created on `qh`'s queue.
    ///
    /// # Errors
    ///
    /// A size past the protocol's `int`, or the memory file's failure.
    pub(super) fn create<S>(
        spec: &BufferSpec,
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<S>,
    ) -> io::Result<Self>
    where
        S: Dispatch<wl_shm_pool::WlShmPool, ()> + Dispatch<wl_buffer::WlBuffer, ()> + 'static,
    {
        // `check_buffer` bounds every one of these to the protocol's `int`.
        let too_large = || io::Error::other("the frame does not fit the protocol");
        let size = i32::try_from(spec.bytes()).map_err(|_| too_large())?;
        let width = i32::try_from(spec.width).map_err(|_| too_large())?;
        let height = i32::try_from(spec.height).map_err(|_| too_large())?;
        let stride = i32::try_from(spec.stride).map_err(|_| too_large())?;
        let format = match spec.format {
            PixelFormat::Argb8888 => wl_shm::Format::Argb8888,
            PixelFormat::Xrgb8888 => wl_shm::Format::Xrgb8888,
        };
        let fd = memfd_create("celestina-capture", MemfdFlags::CLOEXEC).map_err(io::Error::from)?;
        let file = File::from(fd);
        file.set_len(spec.bytes())?;
        let pool = shm.create_pool(file.as_fd(), size, qh, ());
        let buffer = pool.create_buffer(0, width, height, stride, format, qh, ());
        Ok(Self { file, pool, buffer })
    }

    /// Destroys the buffer and the pool and closes the memory file.
    pub(super) fn release(self) {
        self.buffer.destroy();
        self.pool.destroy();
        drop(self.file);
    }
}
