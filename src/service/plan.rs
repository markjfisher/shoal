use super::*;
use session::resolve::Index;
#[derive(Clone, Copy)]
pub struct Bound {
    pub pair: Pair,
    pub link: Token,
}
pub struct Row {
    pub pair: Option<Pair>,
    pub link: Option<Token>,
    pub state: &'static str,
    pub reason: String,
    pub feedback: bool,
    pub links: Vec<Value>,
}
impl Row {
    pub fn report(&self, r: &Route, last: Option<&String>) -> Value {
        let next = match self.state {
            "waiting" => "Wait for exact endpoint",
            "blocked" | "conflict" => "Inspect identity, permissions and topology",
            "ready" => "Activate after preview or wait for reconciliation",
            "satisfied" => "No change",
            _ => "Review before editing",
        };
        json!({"intent":r,"pair":self.pair.map(|p|[p.0,p.1]),"state":self.state,
               "reason":self.reason,"links":self.links,"last":last,"next":next})
    }
}
pub fn rows(s: &Session, g: &Graph, owned: &HashSet<Token>) -> Vec<Row> {
    indexed(s, g, owned, &Index::new(g), false)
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
    for r in &s.routes {
        let mut row = Row {
            pair: None,
            link: None,
            state: "blocked",
            reason: String::new(),
            feedback: false,
            links: vec![],
        };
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
                row.links.push(
                    json!({"token":key,"state":state,"owner":owner,"serial":w.link.record.serial}),
                );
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
    rows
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
