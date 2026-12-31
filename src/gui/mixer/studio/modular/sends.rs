use super::*;
use shoal::latency::{Age, Branch, Join, MAX_DELAY, Rule, Summary};
fn time(n: u32) -> String {
    format!(
        "{n} fr · {:.2} ms",
        n as f64 * 1000. / shoal::plugins::RATE as f64
    )
}
fn age(x: Age) -> String {
    match x {
        Age::Empty => "Disconnected".into(),
        Age::Mixed => "Mixed timing".into(),
        Age::Unknown => "Unknown".into(),
        Age::Known(n) => time(n),
    }
}
pub(super) fn branch<'a>(t: Option<&'a Summary>, e: &shoal::network::Cable) -> Option<&'a Branch> {
    t?.merges
        .iter()
        .find(|m| m.join == Join::Cable(e.to))?
        .branches
        .iter()
        .find(|b| b.from == e.from)
}
#[allow(clippy::too_many_arguments)]
pub(super) fn matrix(
    ui: &mut Ui,
    g: &Network,
    v: &mut View,
    edit: bool,
    a: &mut Option<Action>,
    p: &mut Patchbay,
    timing: Option<&Summary>,
    r: &Rack,
    c: &Chain,
) {
    ui.heading("Ordered sends");
    ui.small("Zero gain keeps the connection. Delays are local to this rack.");
    ScrollArea::both().show(ui, |ui| {
        if let Some(t) = timing {
            ui.push_id(g.id, |ui| controls(ui, g, r, c, t, a, edit));
            ui.separator();
        }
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
                    if let Some(b) = branch(timing, e) {
                        ui.label(format!("{}   +{} fr", age(b.arrival), b.delay));
                    } else {
                        ui.label("");
                    }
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

fn frames(ui: &mut Ui, initial: u32) -> Option<u32> {
    let id = ui.next_auto_id().with("frames");
    let mut value = ui.data(|d| d.get_temp::<u32>(id)).unwrap_or(initial);
    ui.add(
        DragValue::new(&mut value)
            .range(0..=MAX_DELAY)
            .suffix(" fr"),
    );
    ui.data_mut(|d| d.insert_temp(id, value));
    ui.button("Apply").clicked().then_some(value)
}
fn controls(
    ui: &mut Ui,
    g: &Network,
    r: &Rack,
    c: &Chain,
    t: &Summary,
    a: &mut Option<Action>,
    edit: bool,
) {
    let mixer = |id| {
        r.outputs
            .iter()
            .find(|o| o.port.id == id)
            .map(|o| o.port.label.clone())
            .or_else(|| {
                r.inputs
                    .iter()
                    .chain(r.returns())
                    .find(|o| o.port.id == id)
                    .map(|o| o.port.label.clone())
            })
            .unwrap_or_else(|| format!("Stage {}", &id.to_string()[..8]))
    };
    ui.heading("Latency");
    if g.id == r.id {
        ui.horizontal_wrapped(|ui| {
            for (out, &x) in r.outputs.iter().zip(&t.outputs) {
                ui.label(&out.port.label);
                ui.colored_label(MINT, age(x));
                ui.separator();
            }
        });
    }
    for node in &g.nodes {
        let Some(p) = instance(c, node.id) else {
            continue;
        };
        let Some(report) = t.reports.get(&node.id) else {
            continue;
        };
        let choice = shoal::latency::rule(Some(g), node.id);
        ui.push_id(node.id, |ui| {
            let actual = report.frames.map(time).unwrap_or_default();
            let used = report
                .effective
                .map(time)
                .unwrap_or_else(|| "Unknown".into());
            CollapsingHeader::new(format!(
                "{}   ·   {} {}   ·   Using {used}",
                node.name, report.source, actual
            ))
            .id_salt("processor")
            .show(ui, |ui| {
                if !edit {
                    ui.small("Enable editing to change alignment.");
                    return;
                }
                ui.horizontal(|ui| {
                    ui.label("Override latency");
                    if let Some(n) = frames(ui, report.effective.unwrap_or(0)) {
                        *a = Some(Action::Timing(Rule::Frames(node.id, n), false))
                    }
                    if choice.is_some() && ui.button("Reset").clicked() {
                        *a = Some(Action::Timing(Rule::Frames(node.id, 0), true))
                    }
                });
                if !p.plugin.modern() {
                    for (i, b) in p
                        .plugin
                        .ports
                        .iter()
                        .enumerate()
                        .filter(|(_, b)| !b.input && !b.audio)
                    {
                        let port = Rule::Port(node.id, i);
                        if shoal::latency::control(p, Some(port)).is_some()
                            && ui
                                .selectable_label(
                                    choice == Some(port),
                                    format!("Use {} as a frame count", b.name),
                                )
                                .clicked()
                        {
                            *a = Some(Action::Timing(port, false))
                        }
                    }
                }
            });
        });
    }
    for m in &t.merges {
        let k = m.join.id();
        let name = match m.join {
            Join::Mixer(id) if g.id == r.id => mixer(id),
            Join::Main(id) if g.node(id).is_some() => {
                format!("{} · Main inputs", g.node(id).unwrap().name)
            }
            Join::Cable(pin)
                if k == g.id || g.node(k).is_some_and(|n| matches!(n.kind, Kind::Mix)) =>
            {
                title(g, pin, false)
            }
            _ => continue,
        };
        ui.push_id(format!("{:?}", m.join), |ui| {
            let header = format!("{name}   ·   {}   ·   {}", m.mode, age(m.total));
            CollapsingHeader::new(header).id_salt("join").default_open(true).show(ui, |ui| {
                if m.mode=="Over budget" {
                    ui.colored_label(GOLD,"No delay applied. A branch exceeds 192,000 frames or the rack has exhausted its delay memory.");
                } else if m.mode=="Unaligned" {
                    ui.colored_label(GOLD,"Auto needs a known arrival on every connected branch. Check unknown or mixed timings below.");
                }
                if edit {
                    ui.horizontal(|ui| {
                        for (label, reset) in [("Auto",true), ("Off",false)] {
                            if ui.selectable_label(m.mode==label,label).clicked() {
                                *a=Some(Action::Timing(Rule::Off(m.join),reset))
                            }
                        }
                        ui.small("Manual delays replace Auto here. Other branches start at zero.");
                    });
                }
                Grid::new("arrival").striped(true).spacing([18.,6.]).show(ui,|ui|{
                    ui.small("Branch");
                    ui.small("Arrival");
                    ui.small("Added delay");
                    if edit {ui.small("Manual delay");}
                    ui.end_row();
                    for b in &m.branches {
                        let src=match m.join {
                            Join::Cable(_)=>title(g,b.from,true),
                            Join::Mixer(_)=>format!("{} {}",if b.from.1==1{"Dry"}else{"Wet"},mixer(b.from.0)),
                            Join::Main(_)=>format!("Input {}",b.from.1+1)
                        };
                        ui.label(src);
                        ui.label(age(b.arrival));
                        ui.colored_label(MINT,format!("+{}",time(b.delay)));
                        if edit {
                            ui.push_id(b.from,|ui|ui.horizontal(|ui|{
                                if let Some(n)=frames(ui,b.delay){
                                    *a=Some(Action::Timing(Rule::Delay(m.join,b.from,n),false))
                                }
                            }));
                        }
                        ui.end_row();
                    }
                });
            });
        });
    }
}
