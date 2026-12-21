//! On a socket-activated desktop SO_PEERCRED identifies the process that
//! listened, even after systemd hands the listener to PipeWire. Keep that
//! credential for observer and worker checks. Pin the service separately.
use super::*;
use std::os::{fd::AsRawFd, unix::fs::FileTypeExt};

pub(super) struct Server {
    pub(super) pid: i32,
    process: fs::File,
    socket: (u64, u64),
    inherited: Option<(PathBuf, u64)>,
}

pub(super) fn endpoint(path: &Path) -> Result<(u64, u64)> {
    let m = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !m.file_type().is_socket() || m.uid() != rustix::process::geteuid().as_raw() {
        return Err("Expected a user-owned PipeWire socket".into());
    }
    Ok((m.dev(), m.ino()))
}

fn listener(path: &Path) -> Result<u64> {
    // The kernel socket inode in /proc/PID/fd differs from the pathname inode.
    let table = fs::read_to_string("/proc/net/unix").map_err(|e| e.to_string())?;
    let mut matches = table.lines().filter_map(|line| {
        let mut fields = line.splitn(2, '/');
        let header = fields.next()?;
        if fields.next()? != path.to_str()?.strip_prefix('/')? {
            return None;
        }
        let mut cols = header.split_ascii_whitespace().skip(3);
        if cols.next()? != "00010000" || cols.next()? != "0001" || cols.next()? != "01" {
            return None;
        }
        cols.next()?.parse::<u64>().ok()
    });
    let inode = matches.next().ok_or("No PipeWire stream listener")?;
    if matches.next().is_some() {
        return Err("Ambiguous PipeWire listener".into());
    }
    Ok(inode)
}

fn service_pid(root: &Path, peer: i32) -> Result<i32> {
    let manager = UnixStream::connect(root.join("systemd/private")).map_err(|e| e.to_string())?;
    let cred = rustix::net::sockopt::socket_peercred(&manager).map_err(|e| e.to_string())?;
    if cred.uid != rustix::process::geteuid() || cred.pid.as_raw_pid() != peer {
        return Err("Desktop listener is neither PipeWire nor the user service manager".into());
    }
    // Discovery only, before starting the observer or any workers.
    let output = Command::new("/usr/bin/systemctl")
        .env_clear()
        .env("XDG_RUNTIME_DIR", root)
        .args([
            "--user",
            "show",
            "--property=MainPID",
            "--value",
            "pipewire.service",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    std::str::from_utf8(&output.stdout)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .filter(|pid| output.status.success() && *pid > 1 && *pid != peer)
        .ok_or_else(|| "No running user pipewire.service".into())
}

const PIPEWIRE: &str = "/usr/bin/pipewire";

impl Server {
    pub(super) fn discover(remote: &Path, peer: i32, socket: (u64, u64)) -> Result<Self> {
        let direct =
            fs::read_link(format!("/proc/{peer}/exe")).ok().as_deref() == Some(Path::new(PIPEWIRE));
        let pid = if direct {
            peer
        } else {
            service_pid(remote.parent().unwrap(), peer)?
        };
        Self::pin(remote, socket, pid, !direct, Path::new(PIPEWIRE))
    }

    fn pin(
        remote: &Path,
        socket: (u64, u64),
        pid: i32,
        activated: bool,
        exe: &Path,
    ) -> Result<Self> {
        // Holding the proc directory prevents a reused PID from satisfying rechecks.
        let process = fs::File::open(format!("/proc/{pid}")).map_err(|e| e.to_string())?;
        let mut server = Self {
            pid,
            process,
            socket,
            inherited: None,
        };
        server.check(remote, exe)?;
        if activated {
            let inode = listener(remote)?;
            let fd = fs::read_dir(server.root().join("fd"))
                .map_err(|e| e.to_string())?
                .flatten()
                .map(|entry| entry.path())
                .find(|p| holds(p, inode))
                .ok_or("PipeWire service does not hold the desktop listener")?;
            server.inherited = Some((fd, inode));
            server.check(remote, exe)?;
        }
        Ok(server)
    }

    fn root(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.process.as_raw_fd()))
    }

    fn check(&self, remote: &Path, exe: &Path) -> Result<()> {
        if self.process.metadata().map_err(|e| e.to_string())?.uid()
            != rustix::process::geteuid().as_raw()
            || fs::read_link(self.root().join("exe")).ok().as_deref() != Some(exe)
            || endpoint(remote)? != self.socket
            || self
                .inherited
                .as_ref()
                .is_some_and(|(fd, inode)| !holds(fd, *inode))
        {
            return Err("Desktop PipeWire process or socket changed".into());
        }
        Ok(())
    }

    pub(super) fn verify(&self, remote: &Path) -> Result<()> {
        self.check(remote, Path::new(PIPEWIRE))
    }
    pub(super) fn activated(&self) -> bool {
        self.inherited.is_some()
    }
}

fn holds(fd: &Path, inode: u64) -> bool {
    fs::metadata(fd).is_ok_and(|m| m.file_type().is_socket() && m.ino() == inode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn inherited_listener_must_belong_to_the_pinned_process() {
        let path = std::env::temp_dir().join(format!("shoal-{}", session::uuid().unwrap()));
        let listener = UnixListener::bind(&path).unwrap();
        let id = endpoint(&path).unwrap();
        let me = std::process::id() as i32;
        let exe = std::env::current_exe().unwrap();
        let direct = Server::pin(&path, id, me, false, &exe).unwrap();
        assert!(!direct.activated());
        assert!(Server::pin(&path, id, me, true, Path::new(PIPEWIRE)).is_err());
        // Two children with identical executables. Only one inherits the FD.
        let mut other = Command::new("/usr/bin/sleep").arg("30").spawn().unwrap();
        let mut holder = Command::new("/usr/bin/sleep")
            .arg("30")
            .stdin(Stdio::from(OwnedFd::from(listener.try_clone().unwrap())))
            .spawn()
            .unwrap();
        let sleep = Path::new("/usr/bin/sleep");
        assert!(Server::pin(&path, id, other.id() as i32, true, sleep).is_err());
        other.kill().unwrap();
        other.wait().unwrap();
        let pin = Server::pin(&path, id, holder.id() as i32, true, sleep).unwrap();
        assert!(pin.activated());
        pin.check(&path, sleep).unwrap();
        holder.kill().unwrap();
        holder.wait().unwrap();
        assert!(pin.check(&path, sleep).is_err());
        fs::remove_file(&path).unwrap();
        let _new = UnixListener::bind(&path).unwrap();
        assert!(direct.check(&path, &exe).is_err());
        assert!(super::listener(&path).is_err());
        fs::remove_file(&path).unwrap();
    }

    #[test]
    #[ignore = "explicit desktop identity probe only, no service, workers or PipeWire requests"]
    fn desktop_identity_only() {
        let path = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap()).join("pipewire-0");
        assert!(desktop(&path));
        let socket = UnixStream::connect(&path).unwrap();
        let peer = rustix::net::sockopt::socket_peercred(&socket)
            .unwrap()
            .pid
            .as_raw_pid();
        assert!(Supervisor::new(&path, peer + 1, true, true).is_err());
        assert!(Supervisor::new(&path, peer, true, false).is_err());
        let sup = Supervisor::new(&path, peer, true, true).unwrap();
        let server = sup.server.as_ref().unwrap();
        sup.verified_socket(&path).unwrap();
        assert!(!sup.has_workers());
        println!(
            "peer {peer} server {} activated {}",
            server.pid,
            server.activated()
        );
    }
}
