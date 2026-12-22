use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Member {
    Node(Token),
    Link(Token),
}

/// Insertion order gives a deterministic fallback when the primary disappears.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Selection(Vec<Member>);

#[derive(Clone, Copy, Debug)]
pub enum Combine {
    Replace,
    Add,
    Toggle,
    Subtract,
}

impl Selection {
    pub fn primary(&self) -> Option<Member> {
        self.0.last().copied()
    }
    pub fn nodes(&self) -> impl DoubleEndedIterator<Item = Token> + '_ {
        self.0.iter().filter_map(|m| {
            if let Member::Node(k) = m {
                Some(*k)
            } else {
                None
            }
        })
    }
    pub fn links(&self) -> impl Iterator<Item = Token> + '_ {
        self.0.iter().filter_map(|m| {
            if let Member::Link(k) = m {
                Some(*k)
            } else {
                None
            }
        })
    }
    pub fn contains(&self, m: Member) -> bool {
        self.0.contains(&m)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn retain(&mut self, mut f: impl FnMut(Member) -> bool) {
        self.0.retain(|m| f(*m))
    }
    pub fn promote(&mut self, m: Member) {
        if !self.contains(m) {
            self.0.clear();
        }
        self.0.retain(|x| *x != m);
        self.0.push(m);
    }
    pub fn combine(&mut self, hits: impl IntoIterator<Item = Member>, mode: Combine) {
        if matches!(mode, Combine::Replace) {
            self.0.clear();
        }
        for m in hits {
            if self.contains(m) {
                if matches!(mode, Combine::Toggle | Combine::Subtract) {
                    self.0.retain(|x| *x != m);
                }
            } else if !matches!(mode, Combine::Subtract) {
                self.0.push(m);
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum Arrange {
    Align(usize, f32),
    Distribute(usize),
}

impl Workspace {
    pub fn ordered<'a>(&self, g: &'a Graph) -> Vec<&'a Card> {
        let mut cards: Vec<_> = g.cards.iter().collect();
        cards.sort_by_key(|c| self.raised.iter().position(|k| *k == c.node.key));
        cards
    }
    pub fn raise(&mut self, k: Token) {
        self.foreground = self.selected.nodes().filter(|n| *n != k).collect();
        self.foreground.push(k);
        self.raised.retain(|x| !self.foreground.contains(x));
        self.raised.extend_from_slice(&self.foreground);
    }
    pub fn layout_edit(&self, g: &Graph, action: Arrange) -> Result<Positions, &'static str> {
        let mut keys: Vec<_> = self.selected.nodes().collect();
        let axis = match action {
            Arrange::Align(i, _) | Arrange::Distribute(i) => i,
        };
        let mut out: Positions = keys.iter().map(|k| (*k, self.positions[k])).collect();
        let sizes: HashMap<_, _> = g
            .cards
            .iter()
            .map(|c| (c.node.key, [CARD_WIDTH, height(c)][axis]))
            .collect();
        match action {
            Arrange::Align(_, fraction) => {
                if keys.len() < 2 {
                    return Err("Select at least two nodes");
                }
                let anchor = *keys.last().unwrap();
                let edge = out[&anchor][axis] + sizes[&anchor] * fraction;
                for (key, pos) in &mut out {
                    if key != &anchor {
                        pos[axis] = edge - sizes[key] * fraction;
                    }
                }
            }
            Arrange::Distribute(_) => {
                if keys.len() < 3 {
                    return Err("Select at least three nodes");
                }
                keys.sort_by(|a, b| out[a][axis].total_cmp(&out[b][axis]).then(a.id.cmp(&b.id)));
                let last = *keys.last().unwrap();
                let start = out[&keys[0]][axis];
                let gap = (out[&last][axis] + sizes[&last]
                    - start
                    - keys.iter().map(|k| sizes[k]).sum::<f32>())
                    / (keys.len() - 1) as f32;
                if gap < 0. {
                    return Err("Move the outer nodes farther apart");
                }
                let mut next = start + sizes[&keys[0]] + gap;
                for k in &keys[1..keys.len() - 1] {
                    out.get_mut(k).unwrap()[axis] = next;
                    next += sizes[k] + gap;
                }
            }
        }
        Ok(out)
    }
    pub fn arrange(&mut self, g: &Graph, action: Arrange) {
        if let Ok(after) = self.layout_edit(g, action) {
            let before = after.keys().map(|k| (*k, self.positions[k])).collect();
            self.apply(&after);
            self.remember(before);
        }
    }
}
