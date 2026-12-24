//! The sandbox probe (threat model 4.1 step 6): every renderer under Berilo
//! must run with seccomp filtering, no new privileges, and its own pid and
//! network namespaces. Read from `/proc`, which the parent's user may read.

use std::{
    fs,
    path::{Path, PathBuf},
};

/// Why the sandbox is not proven on.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProbeError {
    #[error("no renderer process found")]
    NoRenderer,
    #[error("renderer {pid} runs without seccomp filtering")]
    Seccomp { pid: u32 },
    #[error("renderer {pid} may gain privileges")]
    NoNewPrivs { pid: u32 },
    #[error("renderer {pid} shares Berilo's {ns} namespace")]
    Namespace { pid: u32, ns: &'static str },
    #[error("cannot read {0}")]
    Unreadable(String),
}

/// What `/proc/<pid>/status` says about one process's confinement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Confinement {
    pub seccomp: u8,
    pub no_new_privs: bool,
}

/// Reads `Seccomp:` and `NoNewPrivs:` from a status file's text; `None`
/// when either line is missing or not a number.
pub fn parse_status(text: &str) -> Option<Confinement> {
    let field = |name: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|rest| rest.trim().parse::<u8>().ok())
    };
    Some(Confinement {
        seccomp: field("Seccomp:")?,
        no_new_privs: field("NoNewPrivs:")? == 1,
    })
}

/// The parent pid in a `/proc/<pid>/stat` line (field 4, after the
/// parenthesised name, which may itself hold spaces and parentheses).
pub fn parse_ppid(stat: &str) -> Option<u32> {
    let after_name = &stat[stat.rfind(')')? + 1..];
    after_name.split_whitespace().nth(1)?.parse().ok()
}

/// Whether a NUL-separated command line has the exact word `--type=renderer`.
pub fn is_renderer_cmdline(cmdline: &[u8]) -> bool {
    cmdline
        .split(|&b| b == 0)
        .any(|word| word == b"--type=renderer")
}

/// One renderer's facts, as the probe compares them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renderer {
    pub pid: u32,
    pub confinement: Confinement,
    pub ns_pid: PathBuf,
    pub ns_net: PathBuf,
}

/// Checks one renderer against Berilo's own namespaces.
pub fn check(renderer: &Renderer, own_pid: &Path, own_net: &Path) -> Result<(), ProbeError> {
    let pid = renderer.pid;
    if renderer.confinement.seccomp != 2 {
        return Err(ProbeError::Seccomp { pid });
    }
    if !renderer.confinement.no_new_privs {
        return Err(ProbeError::NoNewPrivs { pid });
    }
    if renderer.ns_pid == own_pid {
        return Err(ProbeError::Namespace { pid, ns: "pid" });
    }
    if renderer.ns_net == own_net {
        return Err(ProbeError::Namespace { pid, ns: "network" });
    }
    Ok(())
}

fn link(pid: &str, what: &str) -> Result<PathBuf, ProbeError> {
    let path = format!("/proc/{pid}/ns/{what}");
    fs::read_link(&path).map_err(|_| ProbeError::Unreadable(path))
}

/// The pids under `root` in the process tree (not `root` itself).
pub fn descendants(root: u32) -> Vec<u32> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    let parents: Vec<(u32, u32)> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(|pid| {
            let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            Some((pid, parse_ppid(&stat)?))
        })
        .collect();
    let mut found = vec![root];
    let mut i = 0;
    while i < found.len() {
        let parent = found[i];
        found.extend(
            parents
                .iter()
                .filter(|(_, ppid)| *ppid == parent)
                .map(|(pid, _)| *pid),
        );
        i += 1;
    }
    found.remove(0);
    found
}

/// One process under Berilo, as the probe sees it.
struct Node {
    pid: u32,
    ppid: u32,
    helper: bool,
    zygote: bool,
    renderer_word: bool,
}

fn nodes(root: u32, helper: &Path) -> Vec<Node> {
    let pids = descendants(root);
    pids.into_iter()
        .filter_map(|pid| {
            let dir = format!("/proc/{pid}");
            let ppid = parse_ppid(&fs::read_to_string(format!("{dir}/stat")).ok()?)?;
            let line = fs::read(format!("{dir}/cmdline")).unwrap_or_default();
            let words: Vec<&[u8]> = line.split(|&b| b == 0).collect();
            Some(Node {
                pid,
                ppid,
                helper: fs::read_link(format!("{dir}/exe")).is_ok_and(|exe| exe == helper),
                zygote: words.contains(&&b"--type=zygote"[..]),
                renderer_word: is_renderer_cmdline(&line),
            })
        })
        .collect()
}

/// The renderers under `root`. A renderer forked by Chromium's zygote keeps
/// the zygote's command line, so besides any `--type=renderer` process it is
/// a grandchild of the sandboxed zygote: Berilo → zygote in its own pid
/// namespace → the namespace's init zygote → renderer (checked on CEF 158,
/// 2026-12-20). The structure changing finds none, which fails closed.
pub fn renderers(root: u32, helper: &Path, own_pid_ns: &Path) -> Vec<u32> {
    let all = nodes(root, helper);
    let parent_of = |pid: u32| all.iter().find(|n| n.pid == pid).map(|n| n.ppid);
    let sandboxed_zygotes: Vec<u32> = all
        .iter()
        .filter(|n| n.ppid == root && n.helper && n.zygote)
        .filter(|n| link(&n.pid.to_string(), "pid").is_ok_and(|ns| ns != own_pid_ns))
        .map(|n| n.pid)
        .collect();
    all.iter()
        .filter(|n| n.helper)
        .filter(|n| {
            n.renderer_word
                || (n.zygote
                    && parent_of(n.ppid).is_some_and(|grand| sandboxed_zygotes.contains(&grand)))
        })
        .map(|n| n.pid)
        .collect()
}

/// Probes every renderer under `root` whose executable is `helper`: `Ok` with
/// their number when all are confined and there is at least one.
pub fn probe(root: u32, helper: &Path) -> Result<usize, ProbeError> {
    let own = root.to_string();
    let (own_pid, own_net) = (link(&own, "pid")?, link(&own, "net")?);
    let found = renderers(root, helper, &own_pid);
    if found.is_empty() {
        return Err(ProbeError::NoRenderer);
    }
    for &pid in &found {
        let dir = format!("/proc/{pid}");
        let status = fs::read_to_string(format!("{dir}/status"))
            .map_err(|_| ProbeError::Unreadable(format!("{dir}/status")))?;
        let confinement =
            parse_status(&status).ok_or_else(|| ProbeError::Unreadable(format!("{dir}/status")))?;
        let renderer = Renderer {
            pid,
            confinement,
            ns_pid: link(&pid.to_string(), "pid")?,
            ns_net: link(&pid.to_string(), "net")?,
        };
        check(&renderer, &own_pid, &own_net)?;
    }
    Ok(found.len())
}

/// The `Seccomp` value of every helper child that is not a renderer (GPU,
/// network), logged once and not required (threat model 4.1 step 7).
pub fn other_helpers(root: u32) -> Vec<(u32, Option<u8>)> {
    descendants(root)
        .into_iter()
        .filter(|pid| {
            !fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|line| is_renderer_cmdline(&line))
        })
        .map(|pid| {
            let seccomp = fs::read_to_string(format!("/proc/{pid}/status"))
                .ok()
                .and_then(|text| parse_status(&text))
                .map(|c| c.seccomp);
            (pid, seccomp)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = "Name:\tberilo\nUmask:\t0022\nNoNewPrivs:\t1\nSeccomp:\t2\n\
                          Seccomp_filters:\t1\n";

    fn renderer(seccomp: u8, nnp: bool, pid_ns: &str, net_ns: &str) -> Renderer {
        Renderer {
            pid: 42,
            confinement: Confinement {
                seccomp,
                no_new_privs: nnp,
            },
            ns_pid: PathBuf::from(pid_ns),
            ns_net: PathBuf::from(net_ns),
        }
    }

    #[test]
    fn status_lines_are_read() {
        assert_eq!(
            parse_status(STATUS),
            Some(Confinement {
                seccomp: 2,
                no_new_privs: true
            })
        );
        assert_eq!(parse_status("Seccomp:\t2\n"), None);
    }

    #[test]
    fn ppid_survives_a_name_with_parentheses() {
        assert_eq!(
            parse_ppid("123 (we (ird) name) S 77 123 123 0 -1"),
            Some(77)
        );
    }

    #[test]
    fn renderer_word_must_be_exact() {
        assert!(is_renderer_cmdline(
            b"/usr/lib/berilo\0--type=renderer\0--lang=es\0"
        ));
        assert!(!is_renderer_cmdline(b"/x\0--type=renderer-like\0"));
        assert!(!is_renderer_cmdline(b"/x\0--type=gpu-process\0"));
    }

    #[test]
    fn unconfined_renderer_fails() {
        let own = (Path::new("pid:[1]"), Path::new("net:[1]"));
        assert_eq!(
            check(&renderer(2, true, "pid:[2]", "net:[2]"), own.0, own.1),
            Ok(())
        );
        assert_eq!(
            check(&renderer(0, true, "pid:[2]", "net:[2]"), own.0, own.1),
            Err(ProbeError::Seccomp { pid: 42 })
        );
        assert_eq!(
            check(&renderer(2, false, "pid:[2]", "net:[2]"), own.0, own.1),
            Err(ProbeError::NoNewPrivs { pid: 42 })
        );
        assert!(check(&renderer(2, true, "pid:[1]", "net:[2]"), own.0, own.1).is_err());
        assert!(check(&renderer(2, true, "pid:[2]", "net:[1]"), own.0, own.1).is_err());
    }
}
