use fuyu_contracts_agents::Session;

pub fn parents(all: &[&Session], counts: &[bool]) -> Vec<Option<usize>> {
    let direct: Vec<Option<usize>> = all
        .iter()
        .zip(counts)
        .map(|(one, &counts_too)| {
            if !counts_too || one.remote || one.parent_id.is_empty() || one.parent_id == one.id {
                return None;
            }
            all.iter()
                .zip(counts)
                .position(|(known, &ok)| ok && !known.remote && known.agent == one.agent && known.id == one.parent_id)
        })
        .collect();
    (0..all.len()).map(|at| direct[at].filter(|_| root(&direct, at) != at)).collect()
}

pub fn root(parents: &[Option<usize>], from: usize) -> usize {
    let mut at = from;
    for _ in 0..parents.len() {
        match parents[at] {
            Some(parent) if parent != from => at = parent,
            Some(_) => return from,
            None => return at,
        }
    }
    from
}

pub fn order(parents: &[Option<usize>]) -> Vec<usize> {
    let mut out = Vec::with_capacity(parents.len());
    let mut next: Vec<usize> = (0..parents.len()).rev().filter(|&at| parents[at].is_none()).collect();
    while let Some(at) = next.pop() {
        out.push(at);
        next.extend((0..parents.len()).rev().filter(|&child| parents[child] == Some(at)));
    }
    out
}
