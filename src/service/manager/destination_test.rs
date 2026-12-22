use super::*;
use patch::destination::Move;

#[test]
#[ignore = "requires tests/production/destination with a private policy server"]
fn native_destination() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    assert!(home.to_str().unwrap().starts_with("/tmp/shoal-move-"));
    assert_eq!(std::env::var_os("PIPEWIRE_RUNTIME_DIR").unwrap(), home);
    let remote = home.join("pipewire-0");
    let name = "studio";
    let path = home.join("studio.json");
    let mut doc = Session::decode(include_bytes!("../../../tests/m2/sessions/v1.json")).unwrap();
    doc.routes.truncate(1);
    doc.routes[0].output.port = "output_FL".into();
    let mut right = doc.routes[0].clone();
    right.key = "right".into();
    right.output.port = "output_FR".into();
    right.input.port = "playback_FR".into();
    right.input.channel = Some("FR".into());
    right.output.channel = Some("FR".into());
    doc.routes.push(right);
    let mut send = doc.routes[0].clone();
    send.input.node = "record".into();
    send.key = "other-send".into();
    doc.routes.push(send);
    std::fs::write(&path, doc.encode().unwrap()).unwrap();
    let editor = Editor::open(path, doc).unwrap();
    let (feed, view, peer) = connect(&remote, 1);
    let mut m = Manager {
        #[cfg(feature = "studio")]
        studio: None,
        #[cfg(feature = "service-qa")]
        lab: None,
        muted: None,
        model: None,
        remote,
        name: name.into(),
        instance: session::uuid().unwrap(),
        sequence: 0,
        active: false,
        fault: None,
        stopping: false,
        editor,
        feed,
        view,
        peer,
        verified: 0,
        connected: 0,
        reconnect: Instant::now(),
        pending: None,
        moving: None,
        owned: HashSet::new(),
        bindings: HashMap::new(),
        last: HashMap::new(),
        results: VecDeque::new(),
        rows: vec![],
        dirty: true,
        history_gap: false,
        writes: 0,
        watchers: vec![],
        batch: None,
        peak: 0,
        queue_peak: 0,
        dropped: 0,
    };

    fn wait(m: &mut Manager, ready: impl Fn(&Manager) -> bool) {
        let until = Instant::now() + Duration::from_secs(6);
        loop {
            m.poll();
            if ready(m) {
                return;
            }
            assert!(
                Instant::now() < until,
                "{:?} {:?} {:?}",
                m.view.phase,
                m.fault,
                m.rows.iter().map(|r| &r.reason).collect::<Vec<_>>()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let player = |explicit: bool| {
        let mut cmd = std::process::Command::new("pw-cat");
        cmd.args([
            "-p",
            "--raw",
            "--channels=2",
            "--properties={ application.id = org.shoal.fixture media.name = app0 }",
        ]);
        if explicit {
            cmd.arg("--target=null_sink");
        }
        cmd.arg("-")
            .stdin(std::fs::File::open("/dev/zero").unwrap())
            .spawn()
            .unwrap()
    };
    let mut app = player(false);
    m.editor.running(true).unwrap();
    m.active = true;
    wait(&mut m, |m| m.pending.is_none() && m.owned.len() == 3);
    let mut pair = m.rows[0].pair.unwrap();
    let games = pair.1.0;
    let mut sibling = player(false);
    wait(&mut m, |m| m.pending.is_none() && m.owned.len() == 6);
    for to in [Some(games), None] {
        let g = m.view.graph.as_ref().unwrap();
        #[cfg(feature = "gui")]
        let g = &canvas::decode(canvas::projection(g)).unwrap();
        let r = Move::review(g, pair.0.0, to, &m.owned).unwrap();
        assert_eq!(r.release.len(), if to.is_some() { 4 } else { 0 });
        assert_eq!(r.scope, "Output/Audio:application.id:org.shoal.fixture");
        let mut stale = r.clone();
        stale.scope.push_str("-changed");
        assert!(
            m.destination(&serde_json::to_string(&stale).unwrap(), "stale")
                .is_err()
        );
        m.destination(&serde_json::to_string(&r).unwrap(), "review")
            .unwrap();
        wait(&mut m, |m| m.moving.is_none());
        let (_, text, outcome) = m.results.back().unwrap();
        assert!(*outcome == Outcome::Complete, "{text}");
        assert!(r.confirmed(m.view.graph.as_ref().unwrap()));
        if to.is_some() {
            assert_eq!(r.members.len(), 2);
            sibling.kill().unwrap();
            sibling.wait().unwrap();
            wait(&mut m, |m| {
                m.view.graph.as_ref().unwrap().wires.len() == 3 && m.owned.len() == 1
            });
        }
        assert_eq!(m.owned.len(), 1);
        assert_eq!(m.editor.base.routes.len(), 1);
        assert_eq!(m.editor.base.routes[0].key, "other-send");
        let primary = if to.is_some() { games } else { r.sink };
        app.kill().unwrap();
        app.wait().unwrap();
        wait(&mut m, |m| {
            m.view.graph.as_ref().unwrap().policy.streams.is_empty()
        });
        app = player(false);
        wait(&mut m, |m| {
            m.pending.is_none() && m.owned.len() == 1 && {
                let g = m.view.graph.as_ref().unwrap();
                g.wires.len() == 3 && g.wires.iter().filter(|w| w.to.0 == primary).count() == 2
            }
        });
        pair = m.rows[0].pair.unwrap();
        if to.is_some() {
            let mut explicit = player(true);
            wait(&mut m, |m| m.view.graph.as_ref().unwrap().wires.len() == 5);
            let g = m.view.graph.as_ref().unwrap();
            let declared = g.wires.iter().find(|w| w.from.0 != pair.0.0).unwrap();
            assert_eq!(declared.to.0, r.members[0].previous);
            let choice = Move::review(g, declared.from.0, Some(games), &m.owned).unwrap();
            assert_eq!(choice.members.len(), 1);
            m.destination(&serde_json::to_string(&choice).unwrap(), "override")
                .unwrap();
            wait(&mut m, |m| m.moving.is_none());
            assert!(choice.confirmed(m.view.graph.as_ref().unwrap()));
            explicit.kill().unwrap();
            explicit.wait().unwrap();
            wait(&mut m, |m| m.view.graph.as_ref().unwrap().wires.len() == 3);
        }
    }
    // A later move from another desktop control wins.
    let serial = m
        .view
        .graph
        .as_ref()
        .unwrap()
        .cards
        .iter()
        .find(|c| c.node.key == games)
        .unwrap()
        .node
        .record
        .serial
        .unwrap();
    let before = m.writes;
    assert!(
        std::process::Command::new("pw-metadata")
            .args([
                "-n",
                "default",
                &pair.0.0.id.to_string(),
                "target.object",
                &serial.to_string(),
                "Spa:Id"
            ])
            .status()
            .unwrap()
            .success()
    );
    wait(&mut m, |m| {
        let g = m.view.graph.as_ref().unwrap();
        g.wires.len() == 3 && g.wires.iter().filter(|w| w.to.0 == games).count() == 2
    });
    assert_eq!(m.writes, before);
    app.kill().unwrap();
    app.wait().unwrap();
}
