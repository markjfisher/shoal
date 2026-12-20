//! QA only. Sample the latest verified D3 plan into a separate offline
//! process. No feedback enters routing, worker status or expectation tokens.
use super::*;
use crate::offline::{Request, Scene};
use shoal::dsp::Id;
use std::{
    io::{BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, SyncSender, sync_channel},
};

pub(super) struct Lab {
    pub id: Id,
    child: Child,
    send: SyncSender<Request>,
    recv: Receiver<Value>,
    watchers: Vec<Reply>,
    next: Instant,
    stamp: Option<Value>,
    frame: Option<Value>,
    busy: Option<(Instant, Value)>,
    dropped: u64,
    skipped: u64,
    unsampled: bool,
    coalesced: u64,
    trip: bool,
    stale: u64,
    scene: Scene,
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Lab {
    pub fn start(enabled: bool) -> Result<Option<Self>> {
        let Some(id) = std::env::var("SHOAL_OFFLINE_RACK").ok().filter(|_| enabled) else {
            return Ok(None);
        };
        let id = serde_json::from_value(json!(id)).map_err(|e| e.to_string())?;
        let mut child = Command::new(std::env::current_exe().map_err(|e| e.to_string())?)
            .arg("--offline-render")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut input = child.stdin.take().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let (send, jobs) = sync_channel::<Request>(1);
        let (results, recv) = sync_channel(1);
        std::thread::spawn(move || {
            while let Ok(job) = jobs.recv() {
                let bytes = ipc::frame(&json!(job));
                if input.write_all(&bytes).is_err() {
                    break;
                }
                let Ok(line) = ipc::read(&mut output) else {
                    break;
                };
                let Ok(value) = serde_json::from_slice(&line) else {
                    break;
                };
                if results.send(value).is_err() {
                    break;
                }
            }
        });
        Ok(Some(Self {
            id,
            child,
            send,
            recv,
            watchers: vec![],
            next: Instant::now(),
            stamp: None,
            frame: None,
            busy: None,
            dropped: 0,
            skipped: 0,
            unsampled: false,
            coalesced: 0,
            trip: false,
            stale: 0,
            scene: Scene::Tones,
        }))
    }
    fn status(&self) -> Value {
        json!({"version":1,"code":0,"source":"offline","rack":self.id,"stamp":self.stamp,"report":self.frame,
        "pid":self.child.id(),"dropped":self.dropped,"skipped":self.skipped,"stale":self.stale,"coalesced":self.coalesced})
    }
    pub fn subscribe(&mut self, reply: Reply) {
        self.watchers.retain(|w| w.client.strong_count() > 0);
        if self.watchers.len() >= 3 {
            let _ = reply
                .queue
                .try_send(ipc::frame(&error(4, "Offline watcher limit")));
            return;
        }
        if reply.queue.try_send(ipc::frame(&self.status())).is_ok() {
            self.watchers.push(reply)
        }
    }
    fn publish(&mut self) {
        let bytes = ipc::frame(&self.status());
        self.watchers.retain(|w| {
            if w.client.strong_count() == 0 {
                return false;
            }
            if w.queue.try_send(bytes.clone()).is_err() {
                self.dropped += 1;
                false
            } else {
                true
            }
        });
    }
}
impl Manager {
    pub(super) fn lab_poll(&mut self) {
        let Some(lab) = &self.lab else { return };
        let now = Instant::now();
        let tick = now >= lab.next;

        let id = lab.id;
        let bound = self
            .muted
            .as_ref()
            .and_then(|s| s.offline_source(id))
            .filter(|_| self.live() && self.fault.is_none());
        let stamp=bound.map(|(generation,lease)|json!({"instance":self.instance,"generation":generation,"revision":self.editor.base.revision,"ticket":lease.map(|l|&l.ticket)}));
        let lab = self.lab.as_mut().unwrap();
        if stamp != lab.stamp {
            if lab.unsampled {
                lab.coalesced += 1;
            }
            lab.unsampled = stamp.is_some();
            lab.frame = None;
            lab.stamp = stamp;
        }
        if let Ok(report) = lab.recv.try_recv() {
            let (start, key) = lab.busy.take().unwrap();
            if lab.stamp.as_ref() == Some(&key)
                && report["generation"] == key["generation"]
                && report["offline"] == true
                && start.elapsed() < Duration::from_secs(1)
            {
                lab.frame = Some(report);
                lab.publish();
            } else {
                lab.stale += 1;
            }
        }
        if !tick {
            return;
        }
        lab.next = now + Duration::from_millis(100);
        if let Some((at, _)) = &lab.busy {
            lab.skipped += 1;
            if at.elapsed() > Duration::from_millis(500) {
                lab.frame = None;
                lab.publish();
            }
            return;
        }
        let Some((generation, lease)) = bound else {
            lab.publish();
            return;
        };
        let mut plan = self
            .editor
            .base
            .racks
            .iter()
            .flatten()
            .find(|d| d.plan.id == id)
            .unwrap()
            .plan
            .clone();
        if let Some(l) = lease
            && !l.apply_to(&mut plan)
        {
            lab.frame = None;
            lab.publish();
            return;
        }
        let request = Request {
            generation,
            plan,
            rate: 48000,
            scene: if lab.trip { Scene::Trip } else { lab.scene },
            frames: None,
            capture: false,
        };
        if lab.send.try_send(request).is_ok() {
            lab.unsampled = false;
            lab.trip = false;
            lab.busy = Some((now, lab.stamp.clone().unwrap()));
        } else {
            lab.frame = None;
            lab.publish();
        }
    }
    pub(super) fn lab_command(&mut self, msg: &Message) -> Value {
        if msg.op == "offline" {
            return self
                .lab
                .as_ref()
                .map(Lab::status)
                .unwrap_or_else(|| error(2, "Offline diagnostic disabled"));
        }
        if !msg.edit
            || msg.expect.as_ref() != Some(&self.expect())
            || !self.live()
            || self.fault.is_some()
        {
            return error(3, "Require current offline diagnostic review");
        }
        let Some(lab) = &mut self.lab else {
            return error(2, "Offline diagnostic disabled");
        };
        let Ok(scene) = serde_json::from_value(json!(msg.argument)) else {
            return error(2, "Unknown offline input");
        };
        // A requested fault cannot be superseded by ordinary input changes.
        if scene == Scene::Trip {
            lab.trip = true;
        } else {
            lab.scene = scene;
        }
        json!({"version":1,"code":0,"message":"Offline input requested"})
    }
}
