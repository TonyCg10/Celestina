//! Storage streams against a scripted phone on a real loopback session, and
//! through a real mount where the kernel's own ordering matters.

use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::os::unix::fs::FileExt as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use magnetita_link::{DeviceCert, Session};
use magnetita_proto::storage::{
    Data, Done, Entry, OpenRead, OpenWrite, Read, Stat, StatReply, Write, VERSION,
};
use magnetita_proto::{capability, CapabilityVersion};

use super::storage::{self, StorageClient};
use super::storage_stream::Reading;
use super::tests::{phone_offering, prove, test_adapters, test_daemon};
use super::{offered, spawn, LinkWire, PairingArm};
use crate::lock::LockOk;

/// What the scripted phone holds, how it misbehaves and what it was asked.
#[derive(Default)]
struct Script {
    files: Mutex<HashMap<String, Vec<u8>>>,
    /// A read stream is reset after this many bytes.
    cut_at: Option<usize>,
    /// The reason a write stream's second `done` fails with.
    write_fails: Option<&'static str>,
    read_opens: AtomicUsize,
    write_opens: AtomicUsize,
    ranged_reads: AtomicUsize,
    ranged_writes: AtomicUsize,
}

async fn done(session: &Session, request: u32, error: &str) {
    let done = Done {
        request,
        ok: error.is_empty(),
        error: error.into(),
    };
    let _ = session
        .send_message(capability::STORAGE, Done::KIND, done.encode())
        .await;
}

fn put(script: &Script, path: &str, offset: u64, bytes: &[u8]) {
    let mut files = script.files.lock_ok();
    let file = files.entry(path.to_owned()).or_default();
    let offset = offset as usize;
    file.resize(file.len().max(offset + bytes.len()), 0);
    file[offset..offset + bytes.len()].copy_from_slice(bytes);
}

async fn answer(session: Arc<Session>, script: Arc<Script>) {
    while let Ok(env) = session.recv().await {
        if env.capability != capability::STORAGE {
            continue;
        }
        let file = |path: &str| script.files.lock_ok().get(path).cloned();
        match env.kind {
            Stat::KIND => {
                let stat = Stat::decode(&env.body).unwrap();
                let entry = file(&stat.path).map(|bytes| Entry {
                    name: stat.path.clone(),
                    dir: false,
                    size: bytes.len() as u64,
                    mtime_ms: 0,
                });
                let reply = StatReply {
                    request: stat.request,
                    entry,
                };
                let _ = session
                    .send_message(capability::STORAGE, StatReply::KIND, reply.encode())
                    .await;
            }
            Read::KIND => {
                script.ranged_reads.fetch_add(1, Ordering::SeqCst);
                let read = Read::decode(&env.body).unwrap();
                let bytes = file(&read.path).unwrap_or_default();
                let from = (read.offset as usize).min(bytes.len());
                let to = (from + read.len as usize).min(bytes.len());
                let data = Data {
                    request: read.request,
                    bytes: bytes[from..to].to_vec(),
                    error: String::new(),
                };
                let _ = session
                    .send_message(capability::STORAGE, Data::KIND, data.encode())
                    .await;
            }
            Write::KIND => {
                script.ranged_writes.fetch_add(1, Ordering::SeqCst);
                let write = Write::decode(&env.body).unwrap();
                if write.truncate {
                    script.files.lock_ok().remove(&write.path);
                }
                put(&script, &write.path, write.offset, &write.bytes);
                done(&session, write.request, "").await;
            }
            OpenRead::KIND => {
                script.read_opens.fetch_add(1, Ordering::SeqCst);
                let open = OpenRead::decode(&env.body).unwrap();
                let bytes = file(&open.path).unwrap_or_default();
                let cut = script.cut_at;
                let transfers = session.transfers();
                tokio::spawn(async move {
                    let mut stream = transfers.open(open.transfer).await.unwrap();
                    let rest = &bytes[(open.offset as usize).min(bytes.len())..];
                    let sent = cut.map_or(rest.len(), |cut| cut.min(rest.len()));
                    if stream.write_all(&rest[..sent]).await.is_err() {
                        return;
                    }
                    if cut.is_some() {
                        // Long enough for the bytes to leave before the reset.
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        let _ = stream.reset(0u32.into());
                    } else {
                        let _ = stream.finish();
                        let _ = stream.stopped().await;
                    }
                });
            }
            OpenWrite::KIND => {
                script.write_opens.fetch_add(1, Ordering::SeqCst);
                let open = OpenWrite::decode(&env.body).unwrap();
                let expected = session.transfers().expect(open.transfer).unwrap();
                done(&session, open.request, "").await;
                let session = Arc::clone(&session);
                let script = Arc::clone(&script);
                tokio::spawn(async move {
                    let mut stream = expected.stream().await.unwrap();
                    let bytes = stream.read_to_end(64 << 20).await.unwrap();
                    match script.write_fails {
                        Some(why) => done(&session, open.request, why).await,
                        None => {
                            put(&script, &open.path, open.offset, &bytes);
                            done(&session, open.request, "").await;
                        }
                    }
                });
            }
            _ => {}
        }
    }
}

/// A paired phone running `script`, and the daemon's client for it.
struct Rig {
    rt: tokio::runtime::Runtime,
    client: Arc<StorageClient>,
    script: Arc<Script>,
    session: Arc<Session>,
    _wire: LinkWire,
}

fn rig(tag: &str, storage_version: u16, script: Script) -> Rig {
    let cert = DeviceCert::generate("desktop");
    let daemon = test_daemon(&cert);
    let arm = PairingArm::default();
    let (wire, addr) = spawn(
        daemon,
        cert.clone(),
        "desktop".into(),
        arm.clone(),
        "127.0.0.1:0".parse().unwrap(),
        false,
        test_adapters(),
    )
    .unwrap();
    let desktop_fp = magnetita_link::fingerprint_of(&cert.chain().unwrap()[0]);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut offer: Vec<CapabilityVersion> = offered();
    for offered in &mut offer {
        if offered.capability == capability::STORAGE {
            offered.version = storage_version;
        }
    }
    let (phone, phone_fp) = rt.block_on(async { phone_offering(tag, offer) });
    let id = magnetita_link::device_id_of(&phone_fp);
    let uri = arm.arm("desktop", desktop_fp, vec![addr.to_string()]);
    let (session, _) = rt.block_on(prove(&phone, phone_fp, &uri));
    let session = Arc::new(session);
    let script = Arc::new(script);
    rt.spawn(answer(Arc::clone(&session), Arc::clone(&script)));
    let deadline = Instant::now() + Duration::from_secs(10);
    let client = loop {
        if let Some(client) = storage::clients().lock_ok().get(&id).cloned() {
            break client;
        }
        assert!(Instant::now() < deadline, "no storage client");
        std::thread::sleep(Duration::from_millis(20));
    };
    Rig {
        rt,
        client,
        script,
        session,
        _wire: wire,
    }
}

/// The rig's phone mounted in a directory of its own, unmounted on drop.
struct Mounted {
    _fs: fuser::BackgroundSession,
    at: PathBuf,
}

impl Rig {
    fn mount(&self, tag: &str) -> Mounted {
        let at = std::env::temp_dir().join(format!("magnetita-{tag}-{}", std::process::id()));
        let fs = storage::mount(Arc::clone(&self.client), self.rt.handle().clone(), &at).unwrap();
        Mounted { _fs: fs, at }
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.session.close("done");
    }
}

fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|at| (at % 251) as u8).collect()
}

fn holding(name: &str, bytes: Vec<u8>) -> Script {
    Script {
        files: Mutex::new(HashMap::from([(name.to_owned(), bytes)])),
        ..Script::default()
    }
}

/// Reads through the mount the way `cp` does, a buffer at a time.
fn read_through(path: PathBuf) -> std::io::Result<Vec<u8>> {
    let mut file = std::fs::File::open(path)?;
    let mut all = Vec::new();
    let mut buf = vec![0; 128 * 1024];
    loop {
        match file.read(&mut buf)? {
            0 => return Ok(all),
            n => all.extend_from_slice(&buf[..n]),
        }
    }
}

#[test]
fn sequential_reads_come_from_one_stream() {
    let big = pattern(8 << 20);
    let rig = rig("stream-read", VERSION, holding("big.bin", big.clone()));
    let mount = rig.mount("stream-read");
    let read = read_through(mount.at.join("big.bin")).unwrap();
    assert!(read == big, "{} bytes read", read.len());
    assert_eq!(rig.script.read_opens.load(Ordering::SeqCst), 1);
    assert!(rig.script.ranged_reads.load(Ordering::SeqCst) <= 2);
}

#[test]
fn a_seek_drops_the_stream() {
    let big = pattern(4 << 20);
    let rig = rig("stream-seek", VERSION, holding("big.bin", big.clone()));
    let len = big.len() as u64;
    let mut reading = Reading::default();
    let size = 600 << 10;
    let mut read = |offset: usize, len: u64| {
        rig.rt
            .block_on(reading.read(&rig.client, "big.bin", offset as u64, size as u32, len))
    };
    let at = |offset: usize| Ok(Some(big[offset..offset + size].to_vec()));
    assert_eq!(read(0, len), Ok(None), "one read is not a run");
    assert_eq!(read(size, len), at(size));
    assert_eq!(read(2 * size, len), at(2 * size));
    assert_eq!(rig.script.read_opens.load(Ordering::SeqCst), 1);
    // A seek goes back to ranges, however far into the file it lands.
    let seek = 2 << 20;
    assert_eq!(read(seek, len), Ok(None));
    assert_eq!(read(seek + size, len), at(seek + size));
    assert_eq!(rig.script.read_opens.load(Ordering::SeqCst), 2);
    // The file shrank under the stream: a short copy is never the end of it.
    assert!(read(seek + 2 * size, len - 4096).is_err());
    assert!(read(0, len).is_err());
}

#[test]
fn a_small_file_stays_on_ranges() {
    let small = pattern(512 << 10);
    let rig = rig("stream-small", VERSION, holding("small.bin", small.clone()));
    let mount = rig.mount("stream-small");
    assert!(read_through(mount.at.join("small.bin")).unwrap() == small);
    let mut file = std::fs::File::create(mount.at.join("new.bin")).unwrap();
    for chunk in small.chunks(128 * 1024) {
        file.write_all(chunk).unwrap();
    }
    drop(file);
    assert!(rig.script.files.lock_ok()["new.bin"] == small);
    assert_eq!(rig.script.read_opens.load(Ordering::SeqCst), 0);
    assert_eq!(rig.script.write_opens.load(Ordering::SeqCst), 0);
}

#[test]
fn a_second_handle_writes_after_the_first_ones_stream() {
    let rig = rig("stream-two", VERSION, Script::default());
    let mount = rig.mount("stream-two");
    let path = mount.at.join("new.bin");
    let mut big = pattern(4 << 20);
    let mut first = std::fs::File::create(&path).unwrap();
    for chunk in big.chunks(128 * 1024) {
        first.write_all(chunk).unwrap();
    }
    let second = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    second.write_all_at(b"over", (4 << 20) - 4).unwrap();
    second.sync_all().unwrap();
    first.sync_all().unwrap();
    big[(4 << 20) - 4..].copy_from_slice(b"over");
    assert!(rig.script.files.lock_ok()["new.bin"] == big);
}

#[test]
fn a_stream_cut_early_is_an_error_not_the_end() {
    let script = Script {
        cut_at: Some(1 << 20),
        ..holding("big.bin", pattern(4 << 20))
    };
    let rig = rig("stream-cut", VERSION, script);
    let len = 4 << 20;
    let mut reading = Reading::default();
    let mut read = |offset: u64, size: u32| {
        rig.rt
            .block_on(reading.read(&rig.client, "big.bin", offset, size, len))
    };
    assert_eq!(read(0, 4096), Ok(None));
    assert!(read(4096, 2 << 20).is_err());
    // The kernel asks again after an error: no range may answer it.
    assert!(read(4096, 4096).is_err());
    let mount = rig.mount("stream-cut");
    assert!(read_through(mount.at.join("big.bin")).is_err());
}

#[test]
fn sequential_writes_go_on_one_stream() {
    let rig = rig("stream-write", VERSION, Script::default());
    let mount = rig.mount("stream-write");
    let big = pattern(8 << 20);
    let mut file = std::fs::File::create(mount.at.join("new.bin")).unwrap();
    for chunk in big.chunks(128 * 1024) {
        file.write_all(chunk).unwrap();
    }
    assert_eq!(file.metadata().unwrap().len(), big.len() as u64);
    file.sync_all().unwrap();
    drop(file);
    assert!(rig.script.files.lock_ok()["new.bin"] == big);
    // The first MiB went by range, the rest by stream. A flush midway (another
    // test's fork) sends one more MiB by range.
    assert!(rig.script.ranged_writes.load(Ordering::SeqCst) < 32);
    assert!(rig.script.write_opens.load(Ordering::SeqCst) >= 1);
}

#[test]
fn a_failed_write_surfaces_at_flush() {
    let script = Script {
        write_fails: Some("no space"),
        ..Script::default()
    };
    let rig = rig("stream-full", VERSION, script);
    let mount = rig.mount("stream-full");
    let mut file = std::fs::File::create(mount.at.join("new.bin")).unwrap();
    let big = pattern(2 << 20);
    // A write fails too if a flush midway (another test's fork) saw it first.
    let written = big
        .chunks(128 * 1024)
        .try_for_each(|chunk| file.write_all(chunk))
        .and_then(|()| file.sync_all());
    assert!(written.is_err());
}

#[test]
fn a_peer_at_storage_1_uses_ranges() {
    let big = pattern(3 << 20);
    let rig = rig("stream-old", 1, holding("big.bin", big.clone()));
    let mount = rig.mount("stream-old");
    assert!(read_through(mount.at.join("big.bin")).unwrap() == big);
    assert_eq!(rig.script.read_opens.load(Ordering::SeqCst), 0);
    assert!(rig.script.ranged_reads.load(Ordering::SeqCst) >= 3);
}
