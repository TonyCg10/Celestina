//! pacman's configuration as `/usr/bin/pacman-conf` expands it, applied to a
//! libalpm handle the way pacman applies it: everything libalpm leaves to the
//! front end (architectures, directories, signature levels, ignore and hold
//! lists, the download sandbox user, parallel downloads).

use std::fmt;
use std::path::PathBuf;

use alpm::{Alpm, SigLevel, Usage};
use pacmanconf::Config;

/// Fixed paths: root never takes either from the caller's environment.
pub const PACMAN_CONF_BIN: &str = "/usr/bin/pacman-conf";
pub const PACMAN_CONF: &str = "/etc/pacman.conf";

#[derive(Debug)]
pub enum ConfigError {
    Read(pacmanconf::Error),
    SigLevel(String),
    Usage(String),
    Alpm {
        what: &'static str,
        source: alpm::Error,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(source) => write!(f, "cannot read the pacman configuration: {source}"),
            Self::SigLevel(token) => write!(f, "unknown SigLevel {token:?}"),
            Self::Usage(token) => write!(f, "unknown Usage {token:?}"),
            Self::Alpm { what, source } => write!(f, "cannot set {what}: {source}"),
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read(source) => Some(source),
            Self::Alpm { source, .. } => Some(source),
            _ => None,
        }
    }
}

fn alpm_err(what: &'static str) -> impl FnOnce(alpm::Error) -> ConfigError {
    move |source| ConfigError::Alpm { what, source }
}

/// Runs `pacman-conf` on the system configuration.
///
/// # Errors
/// [`ConfigError::Read`] when it cannot run or its output does not parse.
pub fn load() -> Result<Config, ConfigError> {
    Config::options()
        .pacman_conf_bin(PACMAN_CONF_BIN)
        .pacman_conf(PACMAN_CONF)
        .read()
        .map_err(ConfigError::Read)
}

/// What the helper uses from the configuration outside the handle.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub hold_pkgs: Vec<String>,
    pub cache_dirs: Vec<PathBuf>,
    /// Set when `XferCommand` is configured: libalpm's downloader is used
    /// instead, and the window is told.
    pub xfer_ignored: bool,
}

impl Settings {
    #[must_use]
    pub fn from_config(config: &Config) -> Self {
        Self {
            hold_pkgs: config.hold_pkg.clone(),
            cache_dirs: config.cache_dir.iter().map(PathBuf::from).collect(),
            xfer_ignored: !config.xfer_command.is_empty(),
        }
    }
}

/// Opens a handle on the configured root and database path and applies
/// every front-end option.
///
/// # Errors
/// [`ConfigError`] on the first option libalpm refuses or a level that does
/// not parse.
pub fn open(config: &Config) -> Result<Alpm, ConfigError> {
    let mut handle = Alpm::new(config.root_dir.as_str(), config.db_path.as_str())
        .map_err(alpm_err("RootDir/DBPath"))?;
    apply(&mut handle, config)?;
    Ok(handle)
}

fn apply(handle: &mut Alpm, config: &Config) -> Result<(), ConfigError> {
    handle
        .set_architectures(config.architecture.iter())
        .map_err(alpm_err("Architecture"))?;
    handle
        .set_cachedirs(config.cache_dir.iter())
        .map_err(alpm_err("CacheDir"))?;
    // Added one by one, after libalpm's own system hook directory.
    for dir in &config.hook_dir {
        handle
            .add_hookdir(dir.as_str())
            .map_err(alpm_err("HookDir"))?;
    }
    handle
        .set_gpgdir(config.gpg_dir.as_str())
        .map_err(alpm_err("GPGDir"))?;
    handle
        .set_logfile(config.log_file.as_str())
        .map_err(alpm_err("LogFile"))?;
    handle
        .set_ignorepkgs(config.ignore_pkg.iter())
        .map_err(alpm_err("IgnorePkg"))?;
    handle
        .set_ignoregroups(config.ignore_group.iter())
        .map_err(alpm_err("IgnoreGroup"))?;
    handle
        .set_noupgrades(config.no_upgrade.iter())
        .map_err(alpm_err("NoUpgrade"))?;
    handle
        .set_noextracts(config.no_extract.iter())
        .map_err(alpm_err("NoExtract"))?;
    handle
        .set_sandbox_user(config.download_user.as_deref())
        .map_err(alpm_err("DownloadUser"))?;
    handle.set_disable_sandbox_filesystem(
        config.disable_sandbox || config.disable_sandbox_filesystem,
    );
    handle.set_disable_sandbox_syscalls(config.disable_sandbox || config.disable_sandbox_syscalls);
    handle.set_use_syslog(config.use_syslog);
    handle.set_check_space(config.check_space);
    handle.set_disable_dl_timeout(config.disable_download_timeout);
    handle.set_parallel_downloads(
        u32::try_from(config.parallel_downloads.max(1)).unwrap_or(u32::MAX),
    );

    let default = sig_level(&config.sig_level)?.unwrap_or(DEFAULT_SIG_LEVEL);
    handle
        .set_default_siglevel(default)
        .map_err(alpm_err("SigLevel"))?;
    let local = sig_level(&config.local_file_sig_level)?.unwrap_or(default);
    handle
        .set_local_file_siglevel(local)
        .map_err(alpm_err("LocalFileSigLevel"))?;
    let remote = sig_level(&config.remote_file_sig_level)?.unwrap_or(default);
    handle
        .set_remote_file_siglevel(remote)
        .map_err(alpm_err("RemoteFileSigLevel"))?;

    for repo in &config.repos {
        let level = sig_level(&repo.sig_level)?.unwrap_or(SigLevel::USE_DEFAULT);
        let usage = usage(&repo.usage)?;
        let db = handle
            .register_syncdb_mut(repo.name.as_str(), level)
            .map_err(alpm_err("a repository"))?;
        for server in &repo.servers {
            db.add_server(server.as_str()).map_err(alpm_err("Server"))?;
        }
        db.set_usage(usage).map_err(alpm_err("Usage"))?;
    }
    Ok(())
}

/// pacman's compiled-in level when the configuration names none.
pub const DEFAULT_SIG_LEVEL: SigLevel = SigLevel::PACKAGE
    .union(SigLevel::PACKAGE_OPTIONAL)
    .union(SigLevel::DATABASE)
    .union(SigLevel::DATABASE_OPTIONAL);

/// A level from pacman-conf's tokens, which it prints fully expanded
/// (`PackageRequired`, `DatabaseOptional`, …). `None` when there are none,
/// meaning "use the default". Same rules as pacman's `process_siglevel`.
///
/// # Errors
/// [`ConfigError::SigLevel`] for an unknown token: the helper fails closed.
pub fn sig_level(tokens: &[String]) -> Result<Option<SigLevel>, ConfigError> {
    if tokens.is_empty() {
        return Ok(None);
    }
    let mut level = SigLevel::NONE;
    for token in tokens {
        let (package, database, word) = if let Some(word) = token.strip_prefix("Package") {
            (true, false, word)
        } else if let Some(word) = token.strip_prefix("Database") {
            (false, true, word)
        } else {
            (true, true, token.as_str())
        };
        let parts = [
            (
                package,
                SigLevel::PACKAGE,
                SigLevel::PACKAGE_OPTIONAL,
                SigLevel::PACKAGE_MARGINAL_OK,
                SigLevel::PACKAGE_UNKNOWN_OK,
            ),
            (
                database,
                SigLevel::DATABASE,
                SigLevel::DATABASE_OPTIONAL,
                SigLevel::DATABASE_MARGINAL_OK,
                SigLevel::DATABASE_UNKNOWN_OK,
            ),
        ];
        for (applies, check, optional, marginal, unknown) in parts {
            if !applies {
                continue;
            }
            match word {
                "Never" => level.remove(check),
                "Optional" => level.insert(check | optional),
                "Required" => {
                    level.insert(check);
                    level.remove(optional);
                }
                "TrustedOnly" => level.remove(marginal | unknown),
                "TrustAll" => level.insert(marginal | unknown),
                _ => return Err(ConfigError::SigLevel(token.chars().take(64).collect())),
            }
        }
    }
    Ok(Some(level))
}

/// A repository's `Usage`; none means all.
///
/// # Errors
/// [`ConfigError::Usage`] for an unknown token.
pub fn usage(tokens: &[String]) -> Result<Usage, ConfigError> {
    if tokens.is_empty() {
        return Ok(Usage::ALL);
    }
    tokens.iter().try_fold(Usage::NONE, |usage, token| {
        let flag = match token.as_str() {
            "All" => Usage::ALL,
            "Sync" => Usage::SYNC,
            "Search" => Usage::SEARCH,
            "Install" => Usage::INSTALL,
            "Upgrade" => Usage::UPGRADE,
            _ => return Err(ConfigError::Usage(token.chars().take(64).collect())),
        };
        Ok(usage | flag)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    /// pacman-conf 7.1's output for a CachyOS-like configuration.
    const EXPANDED: &str = "[options]
RootDir = /
DBPath = /var/lib/pacman/
CacheDir = /var/cache/pacman/pkg/
HookDir = /etc/pacman.d/hooks/
GPGDir = /etc/pacman.d/gnupg/
LogFile = /var/log/pacman.log
DownloadUser = alpm
HoldPkg = pacman
HoldPkg = glibc
Architecture = x86_64
Architecture = x86_64_v2
Architecture = x86_64_v3
Architecture = x86_64_v4
CheckSpace
ParallelDownloads = 5
SigLevel = PackageRequired
SigLevel = PackageTrustedOnly
SigLevel = DatabaseOptional
SigLevel = DatabaseTrustedOnly
LocalFileSigLevel = PackageOptional
LocalFileSigLevel = PackageTrustedOnly
[core]
Usage = All
SigLevel = PackageNever
SigLevel = DatabaseOptional
SigLevel = DatabaseTrustedOnly
Server = https://x/core/os/x86_64
[extra]
Usage = Sync
Usage = Search
Server = https://y
";

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn levels_follow_pacman() {
        let config = Config::from_str(EXPANDED).ok();
        let config = config.as_ref();
        let default = config.and_then(|c| sig_level(&c.sig_level).ok().flatten());
        assert_eq!(
            default,
            Some(SigLevel::PACKAGE | SigLevel::DATABASE | SigLevel::DATABASE_OPTIONAL)
        );
        let local = config.and_then(|c| sig_level(&c.local_file_sig_level).ok().flatten());
        assert_eq!(local, Some(SigLevel::PACKAGE | SigLevel::PACKAGE_OPTIONAL));
        let core = config
            .and_then(|c| c.repos.first())
            .and_then(|r| sig_level(&r.sig_level).ok().flatten());
        assert_eq!(core, Some(SigLevel::DATABASE | SigLevel::DATABASE_OPTIONAL));
        let extra = config
            .and_then(|c| c.repos.get(1))
            .map(|r| sig_level(&r.sig_level).ok().flatten());
        assert_eq!(extra, Some(None));
        assert_eq!(
            sig_level(&words("Optional TrustAll")).ok().flatten(),
            Some(SigLevel::all() - SigLevel::USE_DEFAULT)
        );
        assert!(sig_level(&words("PackageMaybe")).is_err());
    }

    #[test]
    fn usage_and_settings() {
        let config = Config::from_str(EXPANDED).ok();
        let extra = config
            .as_ref()
            .and_then(|c| c.repos.get(1))
            .map(|r| usage(&r.usage).ok());
        assert_eq!(extra, Some(Some(Usage::SYNC | Usage::SEARCH)));
        assert_eq!(usage(&[]).ok(), Some(Usage::ALL));
        assert!(usage(&words("Everything")).is_err());
        let settings = config.as_ref().map(Settings::from_config);
        assert_eq!(
            settings.as_ref().map(|s| s.hold_pkgs.clone()),
            Some(words("pacman glibc"))
        );
        assert_eq!(
            settings.map(|s| s.cache_dirs),
            Some(vec![PathBuf::from("/var/cache/pacman/pkg/")])
        );
        assert_eq!(config.map(|c| c.architecture.len()), Some(4));
    }
}
