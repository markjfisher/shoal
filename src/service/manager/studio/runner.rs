use super::*;
use shoal::plugins::Job;
use std::{
    fs,
    io::{BufReader, Write},
    process::Child,
    sync::mpsc::{self, Receiver, SyncSender},
};

pub(in crate::service::manager) struct Runner {
    child: Child,
    pub(super) verification_start: Option<Instant>,
    tx: SyncSender<Job>,
    rx: Receiver<Result<Value>>,
    waiting: Option<(Instant, u64)>,
    next: Instant,
    pub generation: u64,
    restart: Vec<Id>,
    paths: Vec<PathBuf>,
    pub boundary: Vec<Id>,
    stamps: Vec<(u64, i64, i64)>,
    pub frame: Value,
    frames: u64,
    received: Instant,
    startup_timeout: Duration,
}
fn stamps(paths: &[PathBuf]) -> Result<Vec<(u64, i64, i64)>> {
    use std::os::unix::fs::MetadataExt;
    let mut files = Vec::new();
    for p in paths {
        files.push(p.clone());
        #[cfg(feature = "lv2")]
        if p.is_dir() {
            files.extend(shoal::plugins::bundle_files(p)?)
        }
    }
    files
        .iter()
        .map(|p| {
            fs::symlink_metadata(p)
                .map(|m| (m.ino(), m.ctime(), m.ctime_nsec()))
                .map_err(|_| "Missing plugin · rescan".into())
        })
        .collect()
}
pub(super) struct Transition {
    paths: Vec<PathBuf>,
    restart: Vec<Id>,
    stamps: Vec<(u64, i64, i64)>,
}
impl Runner {
    #[cfg(feature = "private-d5")]
    pub(super) fn starting(&self) -> bool {
        self.frames == 0
    }
    pub(super) fn transition(
        &self,
        old: &Chain,
        new: &Chain,
        paths: Vec<PathBuf>,
    ) -> Result<Transition> {
        let current = stamps(&paths)?;
        if stamps(&self.paths)? != self.stamps {
            return Err("Libraries changed · rescan".into());
        }
        let mut restart = vec![];
        for (p, path) in new.processors.iter().zip(&paths) {
            if let Some(i) = old.processors.iter().position(|o| o.id == p.id) {
                if &self.paths[i] != path {
                    return Err("Library moved · recover first".into());
                }
                let prev = &old.processors[i];
                let retain = p.plugin.modern()
                    && prev.plugin == p.plugin
                    && prev.inputs == p.inputs
                    && prev.outputs == p.outputs
                    && prev.state == p.state;
                if self.restart.contains(&p.id) || (!retain && prev != p) {
                    restart.push(p.id)
                }
            } else {
                restart.push(p.id)
            }
        }
        Ok(Transition {
            paths,
            restart,
            stamps: current,
        })
    }
    pub(super) fn commit(&mut self, t: Transition) {
        self.paths = t.paths;
        self.restart = t.restart;
        self.stamps = t.stamps;
    }

    pub fn verify(&self, c: &Chain, catalog: &Catalog) -> Result<()> {
        if stamps(&self.paths)? != self.stamps {
            return Err("Changed bundle · rescan".into());
        }
        if self.paths.len() == c.processors.len()
            && self.paths.iter().zip(&c.processors).all(|(p, i)| {
                catalog
                    .entries
                    .iter()
                    .any(|(path, d)| p == path && *d == i.plugin)
            })
        {
            Ok(())
        } else {
            Err("Missing or changed library · rescan".into())
        }
    }
    pub fn fresh(&self) -> bool {
        self.received.elapsed() < Duration::from_millis(300)
    }
    pub fn pid(&self) -> u32 {
        self.child.id()
    }
    pub fn start(generation: u64, paths: Vec<PathBuf>, boundary: Vec<Id>) -> Result<Self> {
        Self::spawn(generation, paths, boundary, "render")
    }
    pub fn prepare(job: Job, editor_snapshot: bool) -> Result<Self> {
        let operation = if editor_snapshot {
            "verify-editor"
        } else {
            "prepare"
        };
        let verification_start = editor_snapshot.then(Instant::now);
        let mut r = Self::spawn(0, job.paths.clone(), vec![], operation)?;
        r.verification_start = verification_start;
        if job
            .processors
            .iter()
            .zip(&job.paths)
            .any(|(p, path)| p.plugin.slow_lifecycle(path))
        {
            r.startup_timeout = Duration::from_secs(12);
        }
        r.tx.try_send(job).map_err(|_| "Preparation unavailable")?;
        r.waiting = Some((Instant::now(), 0));
        Ok(r)
    }
    pub fn capture(&mut self) -> Option<Result<HashMap<Id, shoal::plugins::State>>> {
        if self.waiting?.0.elapsed() > self.startup_timeout {
            return Some(Err(format!(
                "Preparation timeout · {} s",
                self.startup_timeout.as_secs()
            )));
        }
        let data = match self.rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => return Some(Err("Preparation disconnected".into())),
            Ok(result) => result,
        };
        Some(data.and_then(|v| {
            if let Some(e) = v["error"].as_str() {
                return Err(e.chars().take(240).collect());
            }
            if stamps(&self.paths)? != self.stamps {
                return Err("Changed bundle".into());
            }
            serde_json::from_value(v["states"].clone()).map_err(|e| e.to_string())
        }))
    }
    fn spawn(generation: u64, paths: Vec<PathBuf>, boundary: Vec<Id>, op: &str) -> Result<Self> {
        let stamps = stamps(&paths)?;
        let mut child = helper()?
            .arg(op)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut input = child.stdin.take().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        // Preparation carries opaque state as well as meter readings.
        let limit = if op != "render" {
            ipc::FRAME
        } else {
            shoal::plugins::RENDER_FEEDBACK
        };
        let (tx, jobs) = mpsc::sync_channel::<Job>(1);
        let (out, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            for job in jobs {
                let answer = (|| {
                    let mut bytes = serde_json::to_vec(&job).map_err(|e| e.to_string())?;
                    if bytes.len() >= ipc::FRAME {
                        return Err("Oversized job".into());
                    }
                    bytes.push(b'\n');
                    input.write_all(&bytes).map_err(|e| e.to_string())?;
                    let data = ipc::read(&mut output)?;
                    if data.len() > limit {
                        return Err("Oversized feedback".into());
                    }
                    serde_json::from_slice(&data).map_err(|e| e.to_string())
                })();
                if out.send(answer).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            verification_start: None,
            restart: vec![],
            tx,
            rx,
            waiting: None,
            next: Instant::now(),
            generation,
            paths,
            boundary,
            stamps,
            frame: Value::Null,
            frames: 0,
            received: Instant::now(),
            startup_timeout: Duration::from_secs(2),
        })
    }
    pub(super) fn poll(
        &mut self,
        plan: &shoal::dsp::Rack,
        chain: &Chain,
        temp: Option<&Adjustment>,
        seq: u64,
    ) -> Result<()> {
        if let Some(status) = self.child.try_wait().map_err(|e| e.to_string())? {
            return Err(format!("Offline process {status}"));
        }
        if let Some((start, sent)) = self.waiting {
            let timeout = if self.frames == 0
                && chain
                    .processors
                    .iter()
                    .zip(&self.paths)
                    .any(|(p, path)| p.plugin.slow_lifecycle(path))
            {
                8
            } else {
                2
            };
            if start.elapsed() > Duration::from_secs(timeout) {
                return Err(format!("Processor timeout · {timeout} s"));
            }
            match self.rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(_) => return Err("Processor disconnected".into()),
                Ok(result) => {
                    let v = result?;
                    if let Some(e) = v["error"].as_str() {
                        return Err(e.chars().take(240).collect());
                    }
                    self.frames += 4800;
                    if v["generation"] != self.generation
                        || v["offline"] != true
                        || v["frames"] != self.frames
                        || !v["meters"].is_object()
                        || !v["readings"].is_object()
                    {
                        return Err("Invalid plugin feedback".into());
                    }
                    if sent == seq {
                        self.received = Instant::now();
                        self.frame = json!({"stamp":seq,"report":v})
                    }
                    self.waiting = None;
                }
            }
        }
        if Instant::now() >= self.next {
            if stamps(&self.paths)? != self.stamps {
                return Err("Changed library · rescan".into());
            }
            let mut processors = processing(&chain.processors);
            if let Some(a) = temp {
                processors
                    .iter_mut()
                    .find(|p| p.id == a.id)
                    .ok_or("Missing processor")?
                    .set(&a.key, a.value)?
            }
            self.tx
                .try_send(Job {
                    restart: std::mem::take(&mut self.restart),
                    network: chain.network.clone(),
                    plan: plan.clone(),
                    processors,
                    paths: self.paths.clone(),
                    generation: self.generation,
                    rate: RATE,
                    samples: None,
                })
                .map_err(|_| "Processor unavailable")?;
            self.waiting = Some((Instant::now(), seq));
            self.next = Instant::now() + Duration::from_millis(100);
        }
        Ok(())
    }
}
impl Drop for Runner {
    fn drop(&mut self) {
        // Closing stdin allows normal deactivate/cleanup. A stuck foreign
        // callback must never hold up the service.
        let (dummy, _) = mpsc::sync_channel(1);
        self.tx = dummy;
        for _ in 0..10 {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(1))
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
