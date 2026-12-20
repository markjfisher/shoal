use super::*;
pub(super) fn matrix(
    ui: &mut Ui,
    g: &Network,
    v: &mut View,
    edit: bool,
    a: &mut Option<Action>,
    p: &mut Patchbay,
    info: &HashMap<(KeyId, Pin), Option<f64>>,
) {
    ui.heading("Ordered sends");
    ui.label("Zero keeps the connection. Unequal or unknown path latency can cause phase cancellation. No compensation.");
    ScrollArea::both().show(ui, |ui| {
        Grid::new(("sends", g.id))
            .min_row_height(34.)
            .show(ui, |ui| {
                for (i, e) in g.cables.iter().enumerate() {
                    let path = ui.selectable_label(
                        v.wire == Some(i),
                        format!(
                            "{}   to   {}",
                            title(g, e.from, true),
                            title(g, e.to, false)
                        ),
                    );
                    if p.clicked(path, &format!("send_path{i}")) {
                        v.wire = Some(i);
                        v.chosen.clear();
                    }
                    weight(ui, i, e.weight, edit, a, p);
                    let value = info[&(g.id, e.from)];
                    let mismatch = g.cables.iter().any(|other| {
                        other.to == e.to
                            && other.from != e.from
                            && (value.is_none() || info[&(g.id, other.from)] != value)
                    });
                    let note = value.map_or_else(|| "unknown".into(), |x| format!("{x:.2} frames"));
                    ui.colored_label(
                        if mismatch { GOLD } else { DIM },
                        format!(
                            "Reported latency   {note}{}",
                            if mismatch { "   ·   Check paths" } else { "" }
                        ),
                    );
                    if g.node(e.from.0).is_some() {
                        if ui.button("Select source").clicked() {
                            v.select(e.from.0)
                        }
                    } else {
                        ui.label("");
                    }
                    if click(ui, p, edit, "Disconnect", &format!("send_disconnect{i}")) {
                        *a = Some(Action::Cut(i))
                    }
                    ui.end_row();
                }
            });
    });
}

// A declared total is meaningful only when all contributors have the
// same known age. Do not invent a latency for a plugin without a report.
pub(super) fn reports(
    g: &Network,
    c: &Chain,
    frame: &Value,
    inputs: &[Option<f64>],
    out: &mut HashMap<(KeyId, Pin), Option<f64>>,
) -> Vec<Option<f64>> {
    let levels = canvas::levels(g);
    let mut list: Vec<_> = g.nodes.iter().collect();
    list.sort_by_key(|n| levels[&n.id]);
    for (i, x) in inputs.iter().enumerate() {
        out.insert((g.id, Pin(g.id, i)), *x);
    }
    let merge = |xs: Vec<Option<f64>>| {
        let first = xs.first().copied().unwrap_or(Some(0.));
        if xs.iter().all(|x| *x == first) {
            first
        } else {
            None
        }
    };
    let incoming = |k: Pin, values: &HashMap<_, _>| {
        merge(
            g.cables
                .iter()
                .filter(|e| e.to == k)
                .map(|e| values[&(g.id, e.from)])
                .collect(),
        )
    };
    for n in list {
        let ins = (0..pins(g, c, n.id, false).len())
            .map(|i| incoming(Pin(n.id, i), out))
            .collect::<Vec<_>>();
        let xs = match &n.kind {
            Kind::Rack(sub) => reports(sub, c, frame, &ins, out),
            Kind::Plugin => {
                let t = instance(c, n.id).unwrap();
                let extra = (0..t.plugin.ports.len())
                    .find(|&i| latency(t, i))
                    .and_then(|i| frame["readings"][t.id.to_string()][t.plugin.key(i)].as_f64());
                vec![merge(ins).zip(extra).map(|(a, b)| a + b); t.plugin.audio(false).count()]
            }
            _ => ins,
        };
        for (i, x) in xs.into_iter().enumerate() {
            out.insert((g.id, Pin(n.id, i)), x);
        }
    }
    (0..g.outputs.len())
        .map(|i| incoming(Pin(g.id, i), out))
        .collect()
}
