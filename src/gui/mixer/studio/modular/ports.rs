use super::*;
use crate::gui::boundary;

use shoal::dsp::Port;
pub(super) struct ChildPorts {
    pub parent: KeyId,
    pub create: bool,
    pub id: KeyId,
    inputs: Vec<Port>,
    outputs: Vec<Port>,
    name: String,
    focused: bool,
}

impl ChildPorts {
    pub fn new(parent: KeyId) -> Result<Self> {
        let port = |name: &str| -> Result<Port> {
            Ok(Port {
                id: fresh()?,
                label: name.into(),
                channel: None,
            })
        };
        Ok(Self {
            parent,
            id: fresh()?,
            inputs: vec![port("In")?],
            outputs: vec![port("Out")?],
            name: "New rack".into(),
            create: true,
            focused: false,
        })
    }
    pub fn existing(parent: &Network, id: KeyId) -> Option<Self> {
        let node = parent.node(id)?;
        let Kind::Rack(child) = &node.kind else {
            return None;
        };
        Some(Self {
            parent: parent.id,
            id,
            inputs: child.inputs.clone(),
            outputs: child.outputs.clone(),
            name: node.name.clone(),
            create: false,
            focused: false,
        })
    }
    pub fn apply(self, root: &mut Network) -> Result<()> {
        let g = root
            .scope_mut(self.parent)
            .ok_or("Parent rack unavailable")?;
        let id = self.id;
        let name = self.name.trim().to_owned();
        if self.create {
            g.insert(
                Node {
                    id,
                    name,
                    kind: Kind::Rack(Box::new(Network {
                        id,
                        inputs: self.inputs,
                        outputs: self.outputs,
                        nodes: vec![],
                        positions: Positions::new(),
                        cables: vec![],
                        timing: vec![],
                    })),
                },
                None,
            )?;
        } else {
            g.boundary(id, self.inputs, self.outputs)?;
            g.nodes
                .iter_mut()
                .find(|n| n.id == id)
                .ok_or("Subrack unavailable")?
                .name = name;
        }
        Ok(())
    }

    pub fn show(
        mut self,
        ctx: &Context,
        p: &mut Patchbay,
        g: &Network,
        edit: bool,
        action: &mut Option<Action>,
    ) -> Option<Self> {
        let mut keep = true;
        let mut apply = false;
        boundary::port_modal(Id::unique(("subrack-ports", self.id))).show(ctx, |ui| {
            boundary::port_layout(ui);
            ui.heading(if self.create {
                "New subrack"
            } else {
                "Manage ports"
            });
            ui.colored_label(
                DIM,
                "Ports appear in the parent rack only. MIDI is inherited.",
            );
            ui.add_enabled_ui(edit, |ui| {
                boundary::rack_name(ui, p, &mut self.name, self.create && !self.focused);
                self.focused = true;
            });
            ui.separator();

            let mut ready = edit;
            let height = (ctx.content_rect().height() - 300.).clamp(120., 520.);
            ScrollArea::vertical()
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (title, list) in [
                        ("Audio inputs", &mut self.inputs),
                        ("Audio outputs", &mut self.outputs),
                    ] {
                        if let Err(e) = ui
                            .add_enabled_ui(edit, |ui| {
                                boundary::rows(ui, p, title, list, |p| p, |p| p)
                            })
                            .inner
                        {
                            ui.colored_label(GOLD, e);
                            ready = false;
                        }
                    }
                    if !self.create {
                        ready &= review(ui, g, &self);
                    }
                });
            if !edit {
                ui.colored_label(
                    GOLD,
                    "Enable Managed Edit and finish pending changes to edit ports.",
                );
            }
            let valid = |name: &str| {
                !name.trim().is_empty() && name.len() <= 256 && !name.chars().any(char::is_control)
            };
            if !valid(&self.name)
                || self
                    .inputs
                    .iter()
                    .chain(&self.outputs)
                    .any(|v| !valid(&v.label) || v.channel.as_deref().is_some_and(|ch| !valid(ch)))
            {
                ui.colored_label(GOLD, "Enter valid names and labels (up to 256 bytes).");
                ready = false;
            }
            if !self.create
                && let Some(node) = g.node(self.id)
                && let Kind::Rack(old) = &node.kind
            {
                ready &= node.name != self.name.trim()
                    || old.inputs != self.inputs
                    || old.outputs != self.outputs;
            }
            ui.separator();
            ui.horizontal(|ui| {
                if click(ui, p, true, "Cancel", "cancel_ports") {
                    keep = false;
                }
                if click(
                    ui,
                    p,
                    ready,
                    if self.create {
                        "Create subrack"
                    } else {
                        "Apply changes"
                    },
                    "apply_ports",
                ) {
                    apply = true;
                }
            });
        });
        if apply && keep {
            *action = Some(Action::Boundary(Box::new(self)));
            None
        } else {
            keep.then_some(self)
        }
    }
}

fn review(ui: &mut Ui, g: &Network, b: &ChildPorts) -> bool {
    let mut ready = true;
    if let Some(child) = g.scope(b.id) {
        for (scope, heading) in [(child, "Internal connections"), (g, "Parent connections")] {
            let mut cables = scope
                .cables
                .iter()
                .filter(|e| e.to.0 == b.id || e.from.0 == b.id)
                .peekable();
            if cables.peek().is_some() {
                ui.separator();
                ui.strong(heading);
                for e in cables {
                    ui.label(format!(
                        "{} to {}",
                        title(scope, e.from, true),
                        title(scope, e.to, false)
                    ));
                }
            }
            use shoal::latency::{Join, Rule};
            for t in &scope.timing {
                if let Rule::Off(Join::Cable(to)) | Rule::Delay(Join::Cable(to), ..) = t
                    && to.0 == b.id
                {
                    ui.label(format!("Timing at {}", title(scope, *to, false)));
                }
                if let Rule::Delay(Join::Cable(_), from, n) = t
                    && from.0 == b.id
                {
                    ui.label(format!(
                        "Delay from {} · {n} frames",
                        title(scope, *from, true)
                    ));
                }
            }
        }
        // Review removals by identity on both sides. The authoritative
        // graph edit validates timing rules and remaps both scopes.
        for (input, old, new) in [
            (true, &child.inputs, &b.inputs),
            (false, &child.outputs, &b.outputs),
        ] {
            for (i, port) in old.iter().enumerate() {
                let pin = Pin(b.id, i);
                if !new.iter().any(|p| p.id == port.id)
                    && (child
                        .cables
                        .iter()
                        .any(|e| if input { e.from == pin } else { e.to == pin })
                        || g.cables
                            .iter()
                            .any(|e| if input { e.to == pin } else { e.from == pin }))
                {
                    ui.colored_label(
                        GOLD,
                        format!("Disconnect {} before removing it", port.label),
                    );
                    ready = false;
                }
            }
        }
    }
    ready
}
