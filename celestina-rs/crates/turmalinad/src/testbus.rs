//! Test-only: a p2p zbus pair standing in for a bus, the server end built by
//! the caller.

use zbus::blocking::connection::Builder;
use zbus::blocking::Connection;
use zbus::connection::socket::Channel;

/// The client end and the server end, which must outlive the client's calls.
pub(crate) fn pair(
    serve: impl FnOnce(Builder<'static>) -> zbus::Result<Builder<'static>> + Send + 'static,
) -> zbus::Result<(Connection, Connection)> {
    let (to_server, to_client) = Channel::pair();
    let guid = zbus::Guid::generate();
    let served = guid.clone();
    let server = std::thread::spawn(move || -> zbus::Result<Connection> {
        serve(Builder::authenticated_socket(to_server, served)?.p2p())?.build()
    });
    let client = Builder::authenticated_socket(to_client, guid)?
        .p2p()
        // A real bus names every caller; a p2p pair does not.
        .unique_name(":1.7")?
        .build()?;
    let server = server
        .join()
        .map_err(|_| zbus::Error::Failure("server thread panicked".into()))??;
    Ok((client, server))
}
