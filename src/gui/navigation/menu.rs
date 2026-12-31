use super::*;
use crate::patch;

pub(super) struct Menu {
    at: Pos2,
    selection: Selection,
    candidates: Vec<Token>,
    context: bool,
    toggle: bool,
    overlap: Vec<Token>,
    hit: Hit,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    Canvas,
    Connection,
    Card(Target),
    Declaration(shoal::dsp::Id),
}
impl Menu {
    fn direct_card(&self, key: Token) -> bool {
        self.context && self.hit == Hit::Card(Target::node(key))
    }
}
impl Navigation {
    pub(super) fn declaration_menu(&mut self, at: Pos2, id: shoal::dsp::Id) {
        self.menu = Some(Menu {
            at,
            selection: self.ws.selected.clone(),
            candidates: vec![],
            context: true,
            toggle: false,
            overlap: vec![],
            hit: Hit::Declaration(id),
        });
    }
    fn creation_menu(&mut self, ui: &mut Ui, at: Pos2) -> bool {
        let Some(state) = self.patch.managed.as_ref().and_then(|a| a.state.clone()) else {
            return false;
        };
        let racks = state.racks.is_some() && state.data["fixture_routing"] == true;
        let devices = state.data["virtual_devices"]["devices"].is_array();
        if !racks && !devices {
            return false;
        }
        let ready = !self.patch.status.pending && !self.patch.status.unknown;
        let edit = ready && self.patch.enabled;
        if racks
            && ui
                .add_enabled(edit, Button::new("New rack…"))
                .on_disabled_hover_text("Requires Managed Edit and no pending operation")
                .clicked()
        {
            self.patch
                .open_boundary(&state, "rack-create", None, ui.ctx());
            if let Some(dialog) = &mut self.patch.boundary {
                dialog.anchor = Some(at);
            }
            return true;
        }
        if devices && self.devices.audio.new_from_menu(ui, &state, edit, at) {
            self.devices.open = true;
            return true;
        }
        ui.separator();
        false
    }

    fn device_menu(&mut self, ui: &mut Ui, c: &Card, direct: bool) -> bool {
        let Some(state) = self.patch.managed.as_ref().and_then(|a| a.state.as_deref()) else {
            return false;
        };
        if self
            .devices
            .audio
            .card_menu(ui, state, c, direct, self.patch.available())
        {
            self.devices.open = true;
            return true;
        }
        false
    }

    fn removable(&self, g: &Graph, k: Token) -> bool {
        self.patch.available() && self.patch.removals(g, &[k]).is_ok()
    }
    pub fn counts(&self, g: &Graph) -> String {
        let set = &self.ws.selected;
        format!(
            "{} nodes    ·    {} connections    ·    {} removable",
            set.nodes().count(),
            set.links().count(),
            set.links().filter(|k| self.removable(g, *k)).count()
        )
    }
    fn removal(&self, g: &Graph) -> Result<Vec<patch::Removal>, String> {
        if self.patch.rack_state().is_some() && !self.patch.enabled {
            return Err("View only · enable editing in Racks".into());
        }
        if !self.patch.enabled {
            return Err("Read only · enable patching".into());
        }
        if !self.patch.available() || self.press.is_some() {
            return Err("Another operation is pending".into());
        }
        if self.ws.selected.nodes().next().is_some() {
            return Err("Select connections only to disconnect links".into());
        }
        let keys = self.ws.selected.links().collect::<Vec<_>>();
        self.patch.removals(g, &keys)
    }
    pub(super) fn remove_selected(&mut self, ctx: &Context, g: &Graph) {
        self.patch.notice = None;
        match self.removal(g) {
            Ok(items) => self.patch.disconnect(ctx, items),
            Err(e) => self.patch.warn(ctx, e),
        }
    }
    pub(super) fn frame_selection(&mut self, g: &Graph) {
        let scene = self.geometry(g);
        let mut bounds = Rect::NOTHING;
        for (k, b) in scene.nodes {
            if self.ws.selected.contains(k) {
                bounds.extend_with(b.0.into());
                bounds.extend_with(b.1.into());
            }
        }
        for (k, path) in scene.wires {
            if self.ws.selected.contains(k) {
                for p in path {
                    bounds.extend_with(p.into());
                }
            }
        }
        if bounds.is_finite() {
            let cam = &mut self.ws.camera;
            let center = cam.world((bounds.center() - self.origin).into());
            cam.scale = (cam.scale
                * (self.size[0] / bounds.width()).min(self.size[1] / bounds.height()))
            .clamp(0.04, 2.2);
            cam.offset = [0, 1].map(|i| self.size[i] * 0.5 - center[i] * cam.scale);
            self.manual_camera = true;
        }
    }
    pub(super) fn open_menu(
        &mut self,
        g: &Graph,
        at: Pos2,
        target: Option<Target>,
        mut candidates: Vec<Token>,
        context: bool,
        toggle: bool,
    ) {
        let hit = match target {
            Some(t) => Hit::Card(t),
            None if candidates.is_empty() => Hit::Canvas,
            None => Hit::Connection,
        };
        let pin = target.filter(|t| t.port.is_some());
        if pin.is_none()
            && let Some(m) = target
                .map(|t| Member::Node(t.node))
                .or_else(|| (candidates.len() == 1).then(|| Member::Link(candidates[0])))
        {
            self.ws.selected.promote(m);
            self.ws.port = None;
            candidates.clear();
        }
        let overlap = self
            .geometry(g)
            .nodes
            .into_iter()
            .rev()
            .filter_map(|(m, b)| match m {
                Member::Node(k) if Rect::from_min_max(b.0.into(), b.1.into()).contains(at) => {
                    Some(k)
                }
                _ => None,
            })
            .collect();
        self.menu = Some(Menu {
            at,
            selection: self.ws.selected.clone(),
            candidates,
            context,
            toggle,
            overlap,
            hit,
        });
    }
    fn link_title(&self, g: &Graph, k: Token) -> String {
        let w = g.wires.iter().find(|w| w.link.key == k).unwrap();
        format!(
            "#{} · {}\n{}\nto {}",
            k.id,
            if self.patch.status.owned.contains(&k) {
                if self.patch.managed.is_some() {
                    "Managed"
                } else {
                    "Temporary"
                }
            } else {
                "External"
            },
            patch::describe(g, w.from, true),
            patch::describe(g, w.to, false)
        )
    }
    pub fn context(&mut self, ui: &Ui, g: &Graph) {
        let Some(mut menu) = self.menu.take() else {
            return;
        };
        if self.ws.selected != menu.selection
            || self.patch.busy()
            || ui.input(|i| {
                i.events.contains(&Event::WindowFocused(false)) || i.key_pressed(Key::Escape)
            })
        {
            return;
        }
        let mut keep = true;
        let area = Area::new(Id::unique("selection menu"))
            .fixed_pos(menu.at)
            .order(Order::Foreground)
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style())
                    .fill(PANEL)
                    .inner_margin(12.)
                    .show(ui, |ui| {
                        ui.set_width(320.);
                        ui.set_max_height((ui.ctx().content_rect().height() - 64.).max(120.));
                        ui.visuals_mut().override_text_color = Some(TEXT);
                        ui.spacing_mut().button_padding = vec2(8., 5.);
                        ScrollArea::vertical()
                            .max_height((ui.ctx().content_rect().height() - 64.).max(120.))
                            .show(ui, |ui| {
                                keep = self.menu_contents(ui, g, &mut menu);
                            });
                    });
            });
        if keep
            && (!area.response.clicked_elsewhere()
                || ui.input(|i| i.pointer.interact_pos() == Some(menu.at)))
        {
            self.menu = Some(menu);
        } else {
            ui.ctx().request_repaint();
        }
    }
    fn menu_contents(&mut self, ui: &mut Ui, g: &Graph, menu: &mut Menu) -> bool {
        if !menu.candidates.is_empty() {
            ui.colored_label(MINT, "Choose a connection");
            for &k in &menu.candidates {
                if ui.button(self.link_title(g, k)).clicked() {
                    if menu.context {
                        self.ws.selected.promote(Member::Link(k));
                        self.ws.port = None;
                        menu.selection = self.ws.selected.clone();
                        menu.candidates.clear();
                        return true;
                    }
                    self.pick(Member::Link(k), menu.toggle);
                    return false;
                }
            }
            return !self.patch.clicked(ui.button("Cancel"), "cancel");
        }
        if !self.patch.enabled
            && !matches!(menu.hit, Hit::Connection)
            && self
                .patch
                .rack_state()
                .is_some_and(|s| s.data["fixture_routing"] == true)
            && ui
                .add_enabled(
                    !self.patch.status.pending && !self.patch.status.unknown,
                    Button::new("Enable editing"),
                )
                .clicked()
        {
            self.patch.enabled = true;
        }
        if let Hit::Declaration(id) = menu.hit {
            return !self.rack_menu(ui, id, true, true);
        }
        if menu.hit == Hit::Canvas && self.creation_menu(ui, menu.at) {
            return false;
        }
        if let Hit::Card(t) = menu.hit
            && t.port.is_some()
        {
            ui.colored_label(MINT, format!("Port #{}", t.port.unwrap().id));
            if ui.button("Inspect port").clicked() {
                self.ws.select(t, false);
                self.search = false;
                self.inspector = true;
                return false;
            }
            if ui.button("Centre port").clicked() {
                self.focus(g, t);
                return false;
            }
            ui.separator();
        }
        if menu.overlap.len() > 1 {
            ui.colored_label(MINT, "Select and raise");
            for &k in &menu.overlap {
                let c = g.cards.iter().find(|c| c.node.key == k).unwrap();
                if ui
                    .button(format!("{} #{}", self.card_title(g, c), k.id))
                    .clicked()
                {
                    self.pick(Member::Node(k), false);
                    self.ws.raise(k);
                    return false;
                }
            }
            ui.separator();
        }
        if self.patch.clicked(ui.button("Fit all"), "fit_all") {
            self.manual_camera = false;
            self.fit_all(g);
            return false;
        }
        if self.patch.rack_state().is_none() && ui.button("Sessions and bookmarks").clicked() {
            self.open_views = true;
            return false;
        }
        let set = &menu.selection;
        if set.is_empty() {
            return true;
        }
        ui.separator();
        ui.colored_label(MINT, self.counts(g));
        if let Some(Member::Link(k)) = set.primary() {
            ui.label(self.link_title(g, k));
        }
        if let Some(Member::Node(k)) = set.primary() {
            let c = g.cards.iter().find(|c| c.node.key == k).unwrap();
            ui.label(format!("{} #{}", self.card_title(g, c), k.id));
            if self.meter_toggle(ui, g, k) {
                return false;
            }
            // Promotion preserves a mixed selection. Only a direct card hit
            // authorises offering removal, never the selection's primary alone.
            let direct = menu.direct_card(k);
            if direct && Self::audio_stream(c) && ui.button("Edit card alias…").clicked() {
                self.edit_alias(k);
                return false;
            }
            let done = if let Some(id) = self.rack_key(k) {
                self.rack_menu(ui, id, direct, false)
            } else {
                self.device_menu(ui, c, direct)
            };
            if done {
                return false;
            }
        }
        if ui.button("Inspect primary").clicked() {
            self.ws.port = None;
            self.inspector = true;
            self.search = false;
            return false;
        }
        if self
            .patch
            .clicked(ui.button("Frame selection"), "frame_selection")
        {
            self.frame_selection(g);
            return false;
        }
        ui.separator();
        for (label, id) in [
            ("Select nodes only", "nodes"),
            ("Select connections only", "links"),
            ("Select removable connections only", "removable"),
            ("Clear selection", "clear"),
        ] {
            if self.patch.clicked(ui.button(label), id) {
                let mut next = set.clone();
                next.retain(|m| match m {
                    Member::Node(_) => id == "nodes",
                    Member::Link(k) => id == "links" || (id == "removable" && self.removable(g, k)),
                });
                self.clear();
                self.ws.selected = next;
                return false;
            }
        }
        if set.nodes().count() >= 2 {
            ui.separator();
            ui.colored_label(MINT, "Arrange selected nodes");
            let mut done = false;
            for (axis, names) in [["Left", "Centre X", "Right"], ["Top", "Centre Y", "Bottom"]]
                .into_iter()
                .enumerate()
            {
                ui.horizontal(|ui| {
                    for (idx, name) in names.into_iter().enumerate() {
                        if self.patch.clicked(ui.button(name), name) {
                            self.ws.arrange(g, Arrange::Align(axis, idx as f32 * 0.5));
                            done = true;
                        }
                    }
                });
            }
            if done {
                return false;
            }
            for (axis, label) in ["Distribute horizontally", "Distribute vertically"]
                .into_iter()
                .enumerate()
            {
                let action = Arrange::Distribute(axis);
                let reason = self.ws.layout_edit(g, action).err();
                let r = ui
                    .add_enabled(reason.is_none(), Button::new(label))
                    .on_disabled_hover_text(reason.unwrap_or_default());
                if self.patch.clicked(r, label) {
                    self.ws.arrange(g, action);
                    return false;
                }
            }
        }
        if set.links().next().is_some() {
            ui.separator();
            let reason = self.removal(g).err();
            if self.patch.clicked(
                ui.add_enabled(reason.is_none(), Button::new("Disconnect selected links")),
                "disconnect",
            ) {
                self.remove_selected(ui.ctx(), g);
                return false;
            }
            if let Some(e) = reason {
                ui.colored_label(DIM, e);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(id: u32) -> Token {
        serde_json::from_value(serde_json::json!({"generation":1,"binding":1,"id":id})).unwrap()
    }

    #[test]
    fn creation_and_removal_follow_the_hit_even_with_a_mixed_selection() {
        let mut nav = Navigation::default();
        let g = Graph::default();
        let open = |nav: &mut Navigation, target, wires| {
            nav.open_menu(&g, Pos2::ZERO, target, wires, true, false);
            nav.menu.take().unwrap()
        };
        let empty = open(&mut nav, None, vec![]);
        assert!(empty.hit == Hit::Canvas && empty.selection.is_empty());
        let mut hits: Vec<_> = (1..=4).map(|id| Member::Node(key(id))).collect();
        hits.push(Member::Link(key(5)));
        nav.ws.selected.combine(hits, Combine::Replace);
        let card = open(&mut nav, Some(Target::node(key(2))), vec![]);
        assert_eq!(card.selection.primary(), Some(Member::Node(key(2))));
        assert_eq!(card.selection.nodes().count(), 4);
        assert_eq!(card.selection.links().count(), 1);
        for id in 1..=4 {
            assert_eq!(card.direct_card(key(id)), id == 2);
        }
        let blank = open(&mut nav, None, vec![]);
        assert!(blank.hit == Hit::Canvas);
        assert_eq!(blank.selection, card.selection);
        assert!(!blank.direct_card(key(2)));
        let port = open(
            &mut nav,
            Some(Target {
                node: key(2),
                port: Some(key(6)),
            }),
            vec![],
        );
        assert!(!port.direct_card(key(2)));
        let link = open(&mut nav, None, vec![key(5)]);
        assert!(link.hit == Hit::Connection && !link.direct_card(key(2)));
        nav.declaration_menu(Pos2::ZERO, shoal::dsp::Id(7));
        let dashed = nav.menu.take().unwrap();
        assert!(dashed.hit == Hit::Declaration(shoal::dsp::Id(7)));
        assert!(!dashed.direct_card(key(2)));
    }
}
