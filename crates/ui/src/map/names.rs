//! Finds room for names on a map.

/// A name that wants to be written beside a dot. Sizes and positions are in points.
#[derive(Clone, Copy, Debug)]
pub struct Name {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Room to leave around the dot.
    pub dot: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

impl Box {
    pub fn meets(&self, b: &Box) -> bool {
        self.x0 < b.x1 && b.x0 < self.x1 && self.y0 < b.y1 && b.y0 < self.y1
    }
}

/// Where a name may stand beside its dot, best first.
fn choices(n: &Name) -> [Box; 8] {
    let Name { x, y, width: w, height: h, dot } = *n;
    let gap = dot + 3.0;
    let at = |x0: f64, y0: f64| Box { x0, y0, x1: x0 + w, y1: y0 + h };
    [
        at(x + gap, y - h / 2.0),
        at(x - gap - w, y - h / 2.0),
        at(x + gap * 0.6, y - gap * 0.6 - h),
        at(x + gap * 0.6, y + gap * 0.6),
        at(x - gap * 0.6 - w, y - gap * 0.6 - h),
        at(x - gap * 0.6 - w, y + gap * 0.6),
        at(x - w / 2.0, y - gap - h),
        at(x - w / 2.0, y + gap),
    ]
}

/// Places names, most important first, so that none lies on another name or on another place's dot. Names without room
/// get nothing, and their dots leave room for others.
pub fn place_names(names: &[Name]) -> Vec<Option<Box>> {
    let mut taken: Vec<Box> = Vec::with_capacity(names.len() * 2);
    names
        .iter()
        .map(|name| {
            let Name { x, y, dot, .. } = *name;
            let own = Box { x0: x - dot, y0: y - dot, x1: x + dot, y1: y + dot };
            if taken.iter().any(|t| t.meets(&own)) {
                return None;
            }
            let found = choices(name).into_iter().find(|b| !taken.iter().any(|t| t.meets(b)))?;
            taken.push(found);
            taken.push(own);
            Some(found)
        })
        .collect()
}
