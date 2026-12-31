//! A cage of `cgsm`'s own, built directly on `bwrap`.
//!
//! Every engine, `ffmpeg` and `ffprobe` call runs inside this cage unless `CGSM_SANDBOX=none` is
//! set in the process environment (where the host is a cage itself). Helpers are found on a fixed
//! list of system folders or on `PATH` only when their canonical path lies inside `/nix/store/`,
//! and there is no uncaged fallback when `bwrap` is absent.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use crate::process::{self, Output};
use crate::{Refusal, Result};

/// The fixed folders searched for system helpers (`bwrap`, `ffmpeg`, `ffprobe`) before `PATH`.
pub const HELPER_DIRS: [&str; 3] = ["/usr/bin", "/bin", "/run/current-system/sw/bin"];

/// Read-only Nix store prefix accepted when resolving a helper via `PATH`.
pub const NIX_STORE: &str = "/nix/store";

/// The `PATH` given to programs inside the cage.
const CAGE_PATH: &str = "/usr/bin:/bin:/run/current-system/sw/bin";

/// Whether the process environment asks for the cage (`CGSM_SANDBOX=none` turns it off).
pub fn sandbox_enabled() -> bool {
    !std::env::var("CGSM_SANDBOX").is_ok_and(|v| v == "none")
}

/// How the cage is recorded in `EngineFacts`.
pub fn sandbox_label(sandbox: bool) -> &'static str {
    if sandbox { "bwrap" } else { "none" }
}

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Finds a helper on the fixed list of system folders, or on `PATH` only when its canonical path
/// lies inside `/nix/store/`.
pub fn helper(name: &str) -> Result<PathBuf> {
    helper_in(name, &HELPER_DIRS, std::env::var_os("PATH").as_deref())
}

/// Resolves `name` from `dirs` first, then `path` when the canonical path lies inside `/nix/store/`.
pub fn helper_in(name: &str, dirs: &[&str], path: Option<&OsStr>) -> Result<PathBuf> {
    if name.contains('/') || name.is_empty() {
        return Err(Refusal::unavailable(format!(
            "helper {name:?}: plain program name"
        )));
    }
    if let Some(found) = dirs
        .iter()
        .map(|dir| Path::new(dir).join(name))
        .find(|p| p.is_file())
    {
        return Ok(found);
    }
    if let Some(cand) = std::env::split_paths(path.unwrap_or_default())
        .map(|dir| dir.join(name))
        .find(|p| is_executable_file(p))
    {
        let canon = cand.canonicalize().map_err(|e| {
            Refusal::unavailable(format!("{name} on PATH ({}): {e}", cand.display()))
        })?;
        if canon.starts_with(NIX_STORE) && canon != Path::new(NIX_STORE) {
            // Keep multicall symlinks inside /nix/store/ (such as coreutils `true -> coreutils`)
            // intact so argv[0] preserves the program name, while never returning a path outside
            // /nix/store/.
            let mut cur = cand;
            for _ in 0..40 {
                if let Some(file) = cur.file_name()
                    && let Some(parent) = cur.parent()
                    && let Ok(p) = parent.canonicalize()
                    && p.starts_with(NIX_STORE)
                {
                    return Ok(p.join(file));
                }
                let Ok(next) = std::fs::read_link(&cur) else {
                    break;
                };
                cur = if next.is_absolute() {
                    next
                } else {
                    cur.parent().unwrap_or_else(|| Path::new("/")).join(next)
                };
            }
            return Ok(canon);
        }
        return Err(Refusal::unavailable(format!(
            "{name} on PATH ({}) resolves to {}, outside {NIX_STORE}",
            cand.display(),
            canon.display()
        )));
    }
    Err(Refusal::unavailable(format!(
        "{name} is missing from {} and {NIX_STORE} on PATH",
        dirs.join(", ")
    )))
}

/// An ordinary uid and gid for `--unshare-user`, never 0: Chrome treats uid 0 as unable to run
/// its own sandbox.
fn ordinary_ids() -> (u32, u32) {
    let uid = match rustix::process::getuid().as_raw() {
        0 => 1000,
        u => u,
    };
    let gid = match rustix::process::getgid().as_raw() {
        0 => 1000,
        g => g,
    };
    (uid, gid)
}

/// Adds read-only mounts for the minimal system tree that node, Chrome and ffmpeg need.
fn bind_system(cmd: &mut Command) {
    if Path::new("/usr").is_dir() {
        cmd.args(["--ro-bind", "/usr", "/usr"]);
    }
    for dir in ["/bin", "/sbin", "/lib", "/lib64"] {
        let p = Path::new(dir);
        let Ok(meta) = std::fs::symlink_metadata(p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            if let Ok(target) = std::fs::read_link(p) {
                cmd.arg("--symlink").arg(target).arg(dir);
            }
        } else if meta.is_dir() {
            cmd.args(["--ro-bind", dir, dir]);
        }
    }
    if Path::new("/nix/store").is_dir() {
        cmd.args(["--ro-bind", "/nix/store", "/nix/store"]);
    }
    for etc in [
        "/etc/ld.so.cache",
        "/etc/ld.so.conf",
        "/etc/ld.so.conf.d",
        "/etc/fonts",
        "/etc/localtime",
        "/etc/nsswitch.conf",
        "/etc/passwd",
        "/etc/group",
    ] {
        if Path::new(etc).exists() {
            cmd.args(["--ro-bind", etc, etc]);
        }
    }
}

/// Whether this kernel allows `bwrap --unshare-user --unshare-pid --proc /proc`.
///
/// Inside an LXC container whose `/proc` carries a non-proc overmount (such as `/.lxc-boot-id` on
/// `/proc/sys/kernel/random/boot_id`), Linux refuses an unprivileged `mount("proc")` with `EPERM`.
/// On a regular host this returns `true` and every caged call gets a private `/proc`.
pub fn private_proc_supported() -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| {
        let Ok(bwrap) = helper("bwrap") else {
            return false;
        };
        let Ok(true_bin) = helper("true") else {
            return false;
        };
        let (uid, gid) = ordinary_ids();
        let mut cmd = Command::new(bwrap);
        bind_system(&mut cmd);
        if Path::new("/run/current-system/sw").is_dir() {
            cmd.args([
                "--ro-bind",
                "/run/current-system/sw",
                "/run/current-system/sw",
            ]);
        }
        cmd.args([
            "--unshare-user",
            "--uid",
            &uid.to_string(),
            "--gid",
            &gid.to_string(),
            "--unshare-pid",
            "--proc",
            "/proc",
            "--",
        ])
        .arg(true_bin);
        cmd.output().is_ok_and(|o| o.status.success())
    })
}

/// The render node for `CGSM_RASTER=card` (`/dev/dri/renderD128` or the first `renderD*`).
pub fn render_node() -> Result<PathBuf> {
    let preferred = PathBuf::from("/dev/dri/renderD128");
    if preferred.exists() {
        return Ok(preferred);
    }
    let mut nodes: Vec<PathBuf> = std::fs::read_dir("/dev/dri")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|n| n.starts_with("renderD"))
        })
        .collect();
    nodes.sort();
    nodes.into_iter().next().ok_or_else(|| {
        Refusal::unavailable("CGSM_RASTER=card: no render node under /dev/dri/renderD*")
    })
}

/// Configuration for one caged call.
pub struct Cage {
    sandbox: bool,
    work: PathBuf,
    ro_binds: Vec<(PathBuf, String)>,
    env: Vec<(String, String)>,
    card: bool,
    need_proc: bool,
}

impl Cage {
    /// A cage whose single writable directory is `work` (mounted at `/work`).
    pub fn new(work: &Path, sandbox: bool) -> Self {
        Cage {
            sandbox,
            work: work.to_owned(),
            ro_binds: Vec::new(),
            env: Vec::new(),
            card: false,
            need_proc: false,
        }
    }

    /// Exposes a host file or directory read-only at `guest` inside the cage.
    pub fn ro_bind(mut self, host: impl Into<PathBuf>, guest: impl Into<String>) -> Self {
        self.ro_binds.push((host.into(), guest.into()));
        self
    }

    /// Sets an environment variable inside the cage.
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    /// Exposes the graphics render node alone (`/dev/dri/renderD*`).
    pub fn card(mut self, card: bool) -> Self {
        self.card = card;
        self
    }

    /// Indicates that the program inside needs `/proc` (Chrome's own sandbox writes
    /// `/proc/self/uid_map`). When the host supports `--proc /proc`, every cage gets a private
    /// `/proc`; otherwise only programs that need it see `/proc`.
    pub fn need_proc(mut self, need: bool) -> Self {
        self.need_proc = need;
        self
    }

    /// The path a program inside the cage uses for a file under `work`.
    pub fn work_path(&self, rel: &str) -> String {
        if self.sandbox {
            if rel.is_empty() {
                "/work".to_owned()
            } else {
                format!("/work/{rel}")
            }
        } else if rel.is_empty() {
            self.work.to_string_lossy().into_owned()
        } else {
            self.work.join(rel).to_string_lossy().into_owned()
        }
    }

    /// Builds the `Command` (wrapped in `bwrap` unless `sandbox` is false).
    pub fn command(&self, program: &str, args: &[String]) -> Result<Command> {
        self.command_in(
            program,
            args,
            &HELPER_DIRS,
            std::env::var_os("PATH").as_deref(),
        )
    }

    /// Builds the `Command`, resolving `bwrap` from `dirs` and `path` (canonical `/nix/store/`).
    pub fn command_in(
        &self,
        program: &str,
        args: &[String],
        dirs: &[&str],
        path: Option<&OsStr>,
    ) -> Result<Command> {
        if !self.sandbox {
            let mut cmd = Command::new(program);
            let home = self.work.join(".home");
            let tmp = self.work.join(".tmp");
            let _ = std::fs::create_dir_all(&home);
            let _ = std::fs::create_dir_all(&tmp);
            cmd.args(args)
                .env_clear()
                .env("PATH", CAGE_PATH)
                .env("HOME", &home)
                .env("TMPDIR", &tmp)
                .env("LANG", "C.UTF-8")
                .env("TZ", "UTC")
                .current_dir(&self.work);
            for (k, v) in &self.env {
                cmd.env(k, v);
            }
            return Ok(cmd);
        }

        let bwrap = helper_in("bwrap", dirs, path)?;
        let (uid, gid) = ordinary_ids();
        let mut cmd = Command::new(bwrap);
        bind_system(&mut cmd);
        if Path::new("/run/current-system/sw").is_dir() {
            cmd.args([
                "--ro-bind",
                "/run/current-system/sw",
                "/run/current-system/sw",
            ]);
        }
        cmd.args([
            "--unshare-user",
            "--uid",
            &uid.to_string(),
            "--gid",
            &gid.to_string(),
            "--unshare-net",
            "--unshare-pid",
            "--unshare-ipc",
            "--unshare-uts",
            "--die-with-parent",
            "--new-session",
            "--clearenv",
            "--dev",
            "/dev",
        ]);
        if self.card {
            let node = render_node()?;
            cmd.arg("--dev-bind").arg(&node).arg(&node);
        }
        if private_proc_supported() {
            cmd.args(["--proc", "/proc"]);
        } else if self.need_proc {
            // Host kernel blocked unprivileged `mount("proc")` (e.g. LXC overmount on /proc/sys);
            // Chrome's own userns sandbox requires /proc/self/* to be writable.
            cmd.args(["--bind", "/proc", "/proc"]);
        }
        cmd.args(["--tmpfs", "/tmp", "--tmpfs", "/run", "--tmpfs", "/home"]);
        if Path::new("/run/current-system/sw").is_dir() {
            cmd.args([
                "--ro-bind",
                "/run/current-system/sw",
                "/run/current-system/sw",
            ]);
        }
        for (host, guest) in &self.ro_binds {
            cmd.arg("--ro-bind").arg(host).arg(guest);
        }
        cmd.arg("--bind").arg(&self.work).arg("/work");
        cmd.args(["--chdir", "/work"]);
        cmd.args([
            "--setenv", "PATH", CAGE_PATH, "--setenv", "HOME", "/home", "--setenv", "TMPDIR",
            "/tmp", "--setenv", "LANG", "C.UTF-8", "--setenv", "TZ", "UTC",
        ]);
        for (k, v) in &self.env {
            cmd.arg("--setenv").arg(k).arg(v);
        }
        cmd.arg("--").arg(program).args(args);
        Ok(cmd)
    }

    pub fn run(&self, program: &str, args: &[String], limit: Duration) -> Result<Output> {
        let mut cmd = self.command(program, args)?;
        process::run(&mut cmd, limit)
    }

    pub fn checked(&self, program: &str, args: &[String], limit: Duration) -> Result<Output> {
        let mut cmd = self.command(program, args)?;
        process::checked(&mut cmd, limit)
    }
}

/// Copies a result out of a cage's work folder after the cage is dead, refusing any symlink along
/// `rel` or at the file itself.
pub fn copy_out(work: &Path, rel: &Path, to: &Path) -> Result<()> {
    let mut cur = work.to_path_buf();
    for comp in rel.components() {
        let Component::Normal(part) = comp else {
            return Err(Refusal::unavailable(format!(
                "output path {}: plain relative path required",
                rel.display()
            )));
        };
        cur.push(part);
        let meta = std::fs::symlink_metadata(&cur).map_err(|e| {
            Refusal::unavailable(format!("output {} is missing: {e}", rel.display()))
        })?;
        if meta.file_type().is_symlink() {
            return Err(Refusal::unavailable(format!(
                "output {}: symlink refused",
                rel.display()
            )));
        }
    }
    let meta = std::fs::symlink_metadata(&cur)
        .map_err(|e| Refusal::unavailable(format!("output {} is missing: {e}", rel.display())))?;
    if !meta.file_type().is_file() {
        return Err(Refusal::unavailable(format!(
            "output {}: not a regular file",
            rel.display()
        )));
    }
    std::fs::copy(&cur, to)
        .map(|_| ())
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", to.display())))
}
