use super::*;
use session::resolve::Index;
#[derive(Clone, Copy)]
pub struct Bound {
    pub pair: Pair,
    pub link: Token,
}
pub struct Row {
    // Only a multi-stream summary has children. Leaves retain exact live tokens.
    members: Vec<Row>,
    pub pair: Option<Pair>,
    pub link: Option<Token>,
    pub state: &'static str,
    pub reason: String,
    pub feedback: bool,
    pub links: Vec<Value>,
}
impl Row {
    pub fn instances(&self) -> &[Self] {
        if self.members.is_empty() {
            std::slice::from_ref(self)
        } else {
            &self.members
        }
    }
    pub fn member(&self, p: Pair) -> Option<&Row> {
        self.instances().iter().find(|m| m.pair == Some(p))
    }
    pub fn attached(&self) -> impl Iterator<Item = Bound> + '_ {
        self.instances()
            .iter()
            .filter(|m| m.state == "satisfied")
            .filter_map(|m| {
                Some(Bound {
                    pair: m.pair?,
                    link: m.link?,
                })
            })
    }
    fn group(mut members: Vec<Row>) -> Row {
        if members.len() == 1 {
            return members.pop().unwrap();
        }
        let n = members.len();
        let satisfied = members.iter().filter(|m| m.state == "satisfied").count();
        let focus = members
            .iter()
            .min_by_key(|m| match m.state {
                "conflict" | "blocked" => 0,
                "waiting" => 1,
                "ready" => 2,
                _ => 3,
            })
            .unwrap();
        Row {
            pair: None,
            link: None,
            state: focus.state,
            reason: format!("{satisfied}/{n} streams satisfied · {}", focus.reason),
            feedback: members.iter().any(|m| m.feedback),
            links: members
                .iter()
                .flat_map(|m| m.links.iter().cloned())
                .collect(),
            members,
        }
    }
    pub fn report(&self, r: &Route, last: Option<&String>) -> Value {
        let next = match self.state {
            "waiting" => "Wait for exact endpoint",
            "blocked" | "conflict" => "Inspect identity, permissions and topology",
            "ready" => "Activate after preview or wait for reconciliation",
            "satisfied" => "No change",
            _ => "Review before editing",
        };
        let mut report = json!({"intent":r,"pair":self.pair,"state":self.state,
               "reason":self.reason,"links":self.links,"last":last,"next":next});
        if !self.members.is_empty() {
            report["streams"] = Value::Array(
                self.members
                    .iter()
                    .map(|m| json!({"pair":m.pair,"state":m.state,"reason":m.reason,"link":m.link}))
                    .collect(),
            );
        }
        report
    }
}
pub fn rows(s: &Session, g: &Graph, owned: &HashSet<Token>) -> Vec<Row> {
    indexed(s, g, owned, &Index::new(g), false)
}
pub fn application_selector<'a>(s: &'a Session, r: &Route) -> Option<&'a session::Selector> {
    let selector = |key: &str| s.nodes.iter().find(|n| n.key == key).map(|n| &n.selector);
    use session::Selector::Application;
    match (selector(&r.output.node)?, selector(&r.input.node)?) {
        (Application { .. }, Application { .. }) => None,
        (app @ Application { class, .. }, _) if class == "Stream/Output/Audio" => Some(app),
        (_, app @ Application { class, .. }) if class == "Stream/Input/Audio" => Some(app),
        _ => None,
    }
}
pub fn indexed(
    s: &Session,
    g: &Graph,
    owned: &HashSet<Token>,
    index: &Index,
    fixture: bool,
) -> Vec<Row> {
    let table: HashMap<_, _> = s
        .nodes
        .iter()
        .map(|n| (n.key.as_str(), &n.selector))
        .collect();
    let mut proposed = vec![];
    let mut rows = Vec::new();
    let mut counts = Vec::new();
    for r in &s.routes {
        // Expand only one application end. Never form a Cartesian product
        // or relax uniqueness of the peer, a port, or a layout anchor.
        let all = application_selector(s, r).map_or(&[][..], |sel| index.streams(sel));
        let streams: Vec<_> = all
            .iter()
            .copied()
            .filter(|c| {
                session::resolve::playback_target(c).is_none()
                    || r.include_target.as_ref().is_some_and(|target| {
                        index.unique(target).is_ok()
                            && session::resolve::declared(g, c)
                                .is_ok_and(|s| s.as_ref() == Some(target))
                    })
            })
            .collect();
        let count = streams.len().max(1);
        counts.push(count);
        for i in 0..count {
            let stream = streams.get(i);
            let mut row = Row {
                members: vec![],
                pair: None,
                link: None,
                state: "blocked",
                reason: String::new(),
                feedback: false,
                links: vec![],
            };
            if stream.is_none() && !all.is_empty() {
                row.state = "waiting";
                row.reason =
                    "Waiting for default playback · streams with explicit destinations excluded"
                        .into();
                rows.push(row);
                continue;
            }
            let resolve = |e: &session::Endpoint, out| {
                if fixture
                    && matches!(table[e.node.as_str()], session::Selector::Rack { .. })
                    && index.unique(table[e.node.as_str()]).is_err()
                {
                    return Err(format!(
                        "{} · Waiting · verified rack binding required",
                        e.node
                    ));
                }
                if let Some(c) = stream
                    && matches!(
                        table[e.node.as_str()],
                        session::Selector::Application { .. }
                    )
                {
                    return Index::port(c, e, out);
                }
                index.endpoint(&table, e, out)
            };
            let a = resolve(&r.output, true);
            let b = resolve(&r.input, false);
            if let (Ok(a), Ok(b)) = (&a, &b) {
                let p = Pair(*a, *b);
                row.pair = Some(p);
                for w in g.wires.iter().filter(|w| p.matches(w)) {
                    let Facts::Link { state, .. } = &w.link.record.facts else {
                        unreachable!()
                    };
                    let key = w.link.key;
                    let owner = if owned.contains(&key) {
                        "service"
                    } else {
                        "external"
                    };
                    row.links.push(json!({
                        "token":key,"state":state,"owner":owner,"serial":w.link.record.serial
                    }));
                    row.link = Some(key);
                    row.reason = format!(
                        "{owner} #{} · {}",
                        key.id,
                        state.as_deref().unwrap_or("unknown")
                    );
                    row.state = if matches!(state.as_deref(), Some("paused" | "active")) {
                        "satisfied"
                    } else {
                        "conflict"
                    };
                }
                if row.links.len() > 1 {
                    row.link = None;
                    row.state = "conflict";
                    row.reason = "Multiple matching links".into();
                } else if row.links.is_empty() && patch::destination::selected(g, a.0) == Some(b.0)
                {
                    row.state = "waiting";
                    row.reason = "Waiting for WirePlumber primary channels".into();
                } else if row.links.is_empty() {
                    match patch::plan(g, p, false, None, owned) {
                        Err(e) => row.reason = e,
                        Ok(_) => {
                            row.state = "ready";
                            row.reason = "Would create".into();
                            if r.paused.is_none() {
                                proposed.push(p);
                            }
                        }
                    }
                }
            } else {
                let issues = [a.err(), b.err()].into_iter().flatten().collect::<Vec<_>>();
                if issues
                    .iter()
                    .all(|e| e.contains(" · Waiting · ") || e.starts_with("Waiting · "))
                {
                    row.state = "waiting";
                }
                row.reason = issues.join(" / ");
            }
            rows.push(row);
        }
    }
    if fixture {
        // Re-evaluate observed paths too. A foreign return through a monitor
        // can close a loop after a perfectly safe activation.
        for row in &mut rows {
            if let Some(p) = row.pair
                && patch::feedback_for(g, &[], &p)
            {
                row.state = "blocked";
                row.feedback = true;
                row.reason = "Observed feedback risk".into();
            }
        }
    }
    if patch::feedback(g, &proposed) {
        for row in &mut rows {
            if let Some(p) = row.pair
                && row.state == "ready"
                && proposed.contains(&p)
                && patch::feedback_for(g, &proposed, &p)
            {
                row.state = "blocked";
                row.feedback = true;
                row.reason = "Combined feedback risk".into();
            }
        }
    }
    if rows.len() == s.routes.len() {
        return rows;
    }
    let mut rows = rows.into_iter();
    counts
        .into_iter()
        .map(|n| Row::group(rows.by_ref().take(n).collect()))
        .collect()
}
pub fn offline(path: &Path, s: Session) -> Value {
    struct Preview(Session, Option<Value>);
    impl crate::observe::Observer for Preview {
        fn finished(&self) -> bool {
            self.1.is_some()
        }
        fn snapshot(
            &mut self,
            inv: &crate::model::Inventory,
            records: Vec<&crate::model::Record>,
        ) -> std::result::Result<(), Box<dyn std::error::Error>> {
            let graph = Graph::project(inv, records);
            let rows = rows(&self.0, &graph, &HashSet::new());
            let mut code = 0;
            let routes = rows
                .iter()
                .zip(&self.0.routes)
                .map(|(row, r)| {
                    if r.paused.is_none() && !matches!(row.state, "ready" | "satisfied") {
                        code = 1;
                    }
                    row.report(r, None)
                })
                .collect::<Vec<_>>();
            self.1 = Some(
                json!({"version":1,"revision":self.0.revision,"code":code,"routes":routes,"plan":session::resolve::preview(&self.0,&graph,&HashSet::new())}),
            );
            Ok(())
        }
    }
    let mut preview = Preview(s, None);
    match crate::observe::observe(path, &mut preview) {
        Ok(()) => preview.1.unwrap(),
        Err(e) => error(4, &e.to_string()),
    }
}
