use super::{Crate, HashSet, Library};

impl Crate {
    // Invalid parent links and cycles have no route from a root. Validation
    // compares the number reachable to the full count before installing a backup.
    pub fn ordered(crates: &[Self], root: Option<usize>, expand: bool) -> Vec<(usize, usize)> {
        let mut children = vec![vec![]; crates.len()];
        let mut stack = Vec::new();
        for (i, c) in crates.iter().enumerate().rev() {
            if let Some(parent) = c.parent {
                if let Some(items) = children.get_mut(parent) {
                    items.push(i);
                }
            } else if root.is_none() {
                stack.push((i, 0));
            }
        }
        if let Some(i) = root {
            stack.push((i, 0));
        }
        let mut tree = Vec::with_capacity(crates.len());
        while let Some((i, depth)) = stack.pop() {
            tree.push((i, depth));
            if expand || !crates[i].collapsed {
                stack.extend(children[i].drain(..).map(|child| (child, depth + 1)));
            }
        }
        tree
    }

    pub fn sibling(crates: &[Self], from: usize, direction: isize) -> Option<usize> {
        if direction != -1 && direction != 1 {
            return None;
        }
        let parent = crates.get(from)?.parent;
        let mut next = from;
        loop {
            next = next.checked_add_signed(direction)?;
            if crates.get(next)?.parent == parent {
                return Some(next);
            }
        }
    }
}

impl Library {
    pub fn crate_members(&self, index: usize) -> Option<Vec<usize>> {
        let c = self.crates.get(index)?;
        if let Some(smart) = &c.smart {
            return Some(if smart.live {
                self.matching_tracks(smart)
            } else {
                c.tracks.clone()
            });
        }
        if c.direct_only || !self.crates.iter().any(|item| item.parent == Some(index)) {
            return Some(c.tracks.clone());
        }
        let mut seen = HashSet::new();
        Some(
            Crate::ordered(&self.crates, Some(index), true)
                .into_iter()
                .filter(|&(i, _)| self.crates[i].smart.is_none())
                .flat_map(|(i, _)| self.crates[i].tracks.iter().copied())
                .filter(|&id| seen.insert(id))
                .collect(),
        )
    }

    pub fn set_parent(&mut self, index: usize, parent: Option<usize>) -> Result<(), String> {
        let mut ancestor = parent;
        while let Some(i) = ancestor {
            if i == index {
                return Err("A crate cannot contain itself.".into());
            }
            ancestor = self.crates.get(i).ok_or("Missing parent crate.")?.parent;
        }
        self.crates.get_mut(index).ok_or("Missing crate.")?.parent = parent;
        let mut ancestor = parent;
        while let Some(i) = ancestor {
            self.crates[i].collapsed = false;
            ancestor = self.crates[i].parent;
        }
        Ok(())
    }

    pub fn toggle_fold(&mut self, index: usize) -> Result<(), String> {
        let c = self.crates.get_mut(index).ok_or("Missing crate.")?;
        c.collapsed = !c.collapsed;
        Ok(())
    }

    pub fn toggle_subcrates(&mut self, index: usize) -> Result<(), String> {
        let c = self.crates.get_mut(index).ok_or("Missing crate.")?;
        c.direct_only = !c.direct_only;
        Ok(())
    }

    pub fn move_crate(&mut self, from: usize, to: usize) -> Result<(), String> {
        let direction = if from < to { 1 } else { -1 };
        if Crate::sibling(&self.crates, from, direction) != Some(to) {
            return Err("Choose an adjacent sibling crate.".into());
        }
        self.crates.swap(from, to);
        for c in &mut self.crates {
            if c.parent == Some(from) {
                c.parent = Some(to);
            } else if c.parent == Some(to) {
                c.parent = Some(from);
            }
        }
        Ok(())
    }

    pub fn remove_crate(&mut self, index: usize) -> Result<(), String> {
        if index >= self.crates.len() {
            return Err("Missing crate.".into());
        }
        let parent = self.crates.remove(index).parent;
        for c in &mut self.crates {
            if c.parent == Some(index) {
                c.parent = parent;
            }
            if let Some(i) = &mut c.parent
                && *i > index
            {
                *i -= 1;
            }
        }
        Ok(())
    }
}

#[test]
fn nested_crate_links_survive_order_and_reject_cycles() {
    let mut lib = Library::open(None).unwrap();
    for name in ["Set", "Warmup", "Other set", "Late", "Opener"] {
        lib.create_crate(name).unwrap();
    }
    lib.set_parent(1, Some(0)).unwrap();
    lib.set_parent(3, Some(0)).unwrap();
    lib.set_parent(4, Some(1)).unwrap();
    assert!(lib.set_parent(0, Some(4)).is_err());
    assert!(lib.set_parent(1, Some(9)).is_err());
    assert!(lib.move_crate(0, 1).is_err());
    lib.move_crate(1, 3).unwrap();
    assert_eq!(lib.crates[4].parent, Some(3));
    lib.move_crate(0, 2).unwrap();
    assert_eq!(lib.crates[3].parent, Some(2));
    lib.remove_crate(3).unwrap();
    assert_eq!(lib.crates[3].name, "Opener");
    assert_eq!(lib.crates[3].parent, Some(2));
    lib.validate_crates().unwrap();
    lib.crates[2].parent = Some(3);
    assert!(lib.validate_crates().is_err());
    lib.crates[2].parent = Some(usize::MAX);
    assert!(lib.validate_crates().is_err());
}
