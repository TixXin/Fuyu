use crate::settings::{Fade, Material};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fading {
    pub after_ms: f64,
    pub down_to: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeeThrough {
    pub material: Material,
    pub fade: Option<Fade>,
    pub ground: f64,
    pub closed: Option<(Material, f64)>,
    pub peek: Option<(Material, f64)>,
    pub island: f64,
    pub idle: Option<Fading>,
}

impl Default for SeeThrough {
    fn default() -> Self {
        Self {
            material: Material::Solid,
            fade: None,
            ground: 1.0,
            closed: None,
            peek: None,
            island: 1.0,
            idle: None,
        }
    }
}

impl SeeThrough {
    pub fn solid(self) -> Self {
        Self {
            idle: self.idle,
            ..Self::default()
        }
    }

    pub fn worn(&self, opened: f64, peeking: bool) -> (Material, f64, f64) {
        let main = (self.material, self.ground);
        let open = self.peek.filter(|_| peeking).unwrap_or(main);
        let closed = self.closed.unwrap_or(main);
        if closed.0 == open.0 {
            (open.0, open.1, 1.0)
        } else if closed.0 == Material::Solid {
            (open.0, open.1, opened)
        } else if open.0 == Material::Solid {
            (closed.0, closed.1, 1.0 - opened)
        } else {
            let now = if opened < 0.5 { closed.0 } else { open.0 };
            (now, (open.1 - closed.1).mul_add(opened, closed.1), 1.0)
        }
    }

    pub fn wears(&self, material: Material) -> bool {
        self.material == material || [self.closed, self.peek].into_iter().flatten().any(|(worn, _)| worn == material)
    }

    pub fn opacity(&self, is_dim: bool) -> f64 {
        match self.idle.filter(|_| is_dim) {
            Some(idle) => self.island.min(idle.down_to),
            None => self.island,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quiet {
    since: Option<f64>,
    after: f64,
}

impl Quiet {
    pub fn watch(&mut self, after: Option<f64>, now: f64) {
        self.since = after.map(|_| self.since.unwrap_or(now));
        self.after = after.unwrap_or_default();
    }

    pub fn touched(&mut self, now: f64) -> bool {
        let was_long = self.is_long(now);
        if let Some(since) = &mut self.since {
            *since = now;
        }
        was_long
    }

    pub fn is_long(&self, now: f64) -> bool {
        self.since.is_some_and(|since| now >= since + self.after)
    }

    pub fn due_at(&self, now: f64) -> Option<f64> {
        let due = self.since.map(|since| since + self.after);
        due.filter(|due| *due > now)
    }
}
