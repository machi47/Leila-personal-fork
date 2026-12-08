//! R7 integration attachment: select native ExecuteCommandLists cut ends.
//!
//! This is a pure, fail-closed policy module; it does not collect accesses.
//! In the runtime, a certificate must describe *all* native operations in an
//! existing Execute scope, including its preludes, driver state, descriptor
//! publication, query resolves, alias/tile operations and externally visible
//! boundaries. Incomplete evidence deliberately retains the original cut.
//! This module is not wired or enabled in the shipped engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    /// Stable physical allocation identity, not a guest virtual address.
    /// Distinct identities MUST have proven nonoverlapping physical backing.
    pub allocation: u64,
    pub allocation_generation: u64,
    pub begin: u64,
    pub end: u64,
    /// Stable native resource identity and recording/lifetime generation.
    pub native: u64,
    pub native_generation: u64,
    /// An exact, host-native layout/access-state contract, not the guest enum.
    pub state: u64,
    pub writes: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Scope<'a> {
    /// Exclusive native-list end, including all of the original scope's
    /// preludes/checks. All input scopes partition the original submission.
    pub end: usize,
    pub queue: u64,
    pub complete: bool,
    /// Proven not to rely on implicit COMMON decay/promotion, split barriers,
    /// ordering between Execute calls or other execute-scope-local state.
    pub scope_independent: bool,
    pub hard_before: bool,
    pub hard_after: bool,
    pub opaque: bool,
    pub accesses: &'a [Access],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Queue,
    ObservableBoundary,
    Incomplete,
    AllocationGeneration,
    NativeGeneration,
    State,
    SameNativeWrite,
    PhysicalAlias,
    Capacity,
    ProofBudget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    Empty,
    Boundary,
    AccessRange,
    Identity,
    Limit,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    /// Includes final end. On Invalid, caller must use ORIGINAL cuts.
    pub ends: Vec<usize>,
    pub retained: Vec<(usize, Reason)>,
}
fn conflict(a: Access, b: Access) -> Option<Reason> {
    if a.allocation == b.allocation && a.allocation_generation != b.allocation_generation {
        return Some(Reason::AllocationGeneration);
    }
    if a.native == b.native {
        if a.native_generation != b.native_generation {
            return Some(Reason::NativeGeneration);
        }
        if a.state != b.state {
            return Some(Reason::State);
        }
        // Resource-level state and UAV ordering can exist even for disjoint
        // ranges. A more ambitious compiler needs a separate, stronger proof.
        if a.writes || b.writes {
            return Some(Reason::SameNativeWrite);
        }
    }
    if a.allocation == b.allocation && a.begin < b.end && b.begin < a.end && a.native != b.native {
        return Some(Reason::PhysicalAlias);
    }
    None
}
fn known(s: &Scope<'_>) -> bool {
    s.complete && s.scope_independent && !s.opaque
}

/// This only removes cuts BETWEEN existing scopes. It never splits an original
/// scope, reorders native lists, alters fences, or creates new work. It checks
/// all earlier scopes in the candidate group, not just the adjacent one.
/// Proof CPU cost is explicitly bounded per candidate group.
pub fn plan(
    scopes: &[Scope<'_>],
    native_count: usize,
    max_group_lists: usize,
    max_comparisons: usize,
) -> Result<Plan, Invalid> {
    if scopes.is_empty() || native_count == 0 {
        return Err(Invalid::Empty);
    }
    if max_group_lists == 0 || max_comparisons == 0 {
        return Err(Invalid::Limit);
    }
    let mut previous = 0;
    for s in scopes {
        if s.end <= previous || s.end > native_count {
            return Err(Invalid::Boundary);
        }
        if s.queue == 0 {
            return Err(Invalid::Identity);
        }
        for a in s.accesses {
            if a.begin >= a.end {
                return Err(Invalid::AccessRange);
            }
            if a.allocation == 0 || a.native == 0 || a.allocation_generation == 0 || a.native_generation == 0 {
                return Err(Invalid::Identity);
            }
        }
        previous = s.end;
    }
    if previous != native_count {
        return Err(Invalid::Boundary);
    }
    let mut result = Plan { ends: Vec::new(), retained: Vec::new() };
    let mut group = 0;
    let mut comparisons = 0usize;
    for i in 1..scopes.len() {
        let p = &scopes[i - 1];
        let n = &scopes[i];
        let begin = if group == 0 { 0 } else { scopes[group - 1].end };
        let mut why = if p.queue != n.queue {
            Some(Reason::Queue)
        } else if p.hard_after || n.hard_before {
            Some(Reason::ObservableBoundary)
        } else if !known(n) || scopes[group..i].iter().any(|s| !known(s)) {
            Some(Reason::Incomplete)
        } else if n.end - begin > max_group_lists {
            Some(Reason::Capacity)
        } else {
            None
        };
        if why.is_none() {
            'outer: for prior in &scopes[group..i] {
                for &a in prior.accesses {
                    for &b in n.accesses {
                        if comparisons >= max_comparisons {
                            why = Some(Reason::ProofBudget);
                            break 'outer;
                        }
                        comparisons += 1;
                        if let Some(reason) = conflict(a, b) {
                            why = Some(reason);
                            break 'outer;
                        }
                    }
                }
            }
        }
        if let Some(reason) = why {
            result.ends.push(p.end);
            result.retained.push((p.end, reason));
            group = i;
            comparisons = 0;
        }
    }
    result.ends.push(native_count);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn a(id: u64, writes: bool) -> Access {
        Access { allocation:id, allocation_generation:1, begin:0, end:65536,
            native:id, native_generation:1, state:1, writes }
    }
    fn s(end:usize, accesses:&[Access]) -> Scope<'_> {
        Scope { end, queue:1, complete:true, scope_independent:true,
            hard_before:false, hard_after:false, opaque:false, accesses }
    }
    #[test]
    fn independent_writers_merge() {
        assert_eq!(plan(&[s(2,&[a(1,true)]),s(4,&[a(2,true)])],4,16,100).unwrap().ends,vec![4]);
    }
    #[test]
    fn identical_read_contracts_merge() {
        assert_eq!(plan(&[s(1,&[a(1,false)]),s(3,&[a(1,false)])],3,16,100).unwrap().ends,vec![3]);
    }
    #[test]
    fn resource_wide_write_dependency_not_removed() {
        let mut other=a(1,false);other.begin=65536;other.end=131072;
        assert_eq!(plan(&[s(1,&[a(1,true)]),s(2,&[other])],2,16,100).unwrap().retained,vec![(1,Reason::SameNativeWrite)]);
    }
    #[test]
    fn nonadjacent_alias_retains_cut() {
        let mut alias=a(1,false);alias.native=3;
        assert_eq!(plan(&[s(1,&[a(1,false)]),s(2,&[a(2,false)]),s(3,&[alias])],3,16,100).unwrap().ends,vec![2,3]);
    }
    #[test]
    fn recycled_mapping_retains_cut_even_when_ranges_disjoint() {
        let mut newer=a(1,false);newer.allocation_generation=2;newer.begin=65536;newer.end=131072;
        assert_eq!(plan(&[s(1,&[a(1,false)]),s(2,&[newer])],2,16,100).unwrap().retained,vec![(1,Reason::AllocationGeneration)]);
    }
    #[test]
    fn recycled_native_identity_retains_cut() {
        let mut newer=a(2,false);newer.native=1;newer.native_generation=2;
        assert_eq!(plan(&[s(1,&[a(1,false)]),s(2,&[newer])],2,16,100).unwrap().retained,vec![(1,Reason::NativeGeneration)]);
    }
    #[test]
    fn different_native_state_retains_cut() {
        let mut newer=a(1,false);newer.state=2;
        assert_eq!(plan(&[s(1,&[a(1,false)]),s(2,&[newer])],2,16,100).unwrap().retained,vec![(1,Reason::State)]);
    }
    #[test]
    fn unknown_is_singleton() {
        let b=Scope{complete:false,..s(2,&[])};
        assert_eq!(plan(&[s(1,&[]),b,s(3,&[])],3,16,100).unwrap().ends,vec![1,2,3]);
    }
    #[test]
    fn scope_decay_and_observable_boundaries_remain() {
        let b=Scope{scope_independent:false,..s(2,&[])};
        let c=Scope{hard_after:true,..s(3,&[])};
        assert_eq!(plan(&[s(1,&[]),b,c,s(4,&[])],4,16,100).unwrap().ends,vec![1,2,3,4]);
    }
    #[test]
    fn cross_queue_never_merges() {
        let b=Scope{queue:2,..s(2,&[])};
        assert_eq!(plan(&[s(1,&[]),b],2,16,100).unwrap().retained,vec![(1,Reason::Queue)]);
    }
    #[test]
    fn group_bound_does_not_split_original_scopes() {
        assert_eq!(plan(&[s(10,&[]),s(11,&[])],11,8,100).unwrap().ends,vec![10,11]);
    }
    #[test]
    fn proof_budget_retains_cut() {
        assert_eq!(plan(&[s(1,&[a(1,false),a(2,false)]),s(2,&[a(3,false)])],2,16,1).unwrap().retained,vec![(1,Reason::ProofBudget)]);
    }
    #[test]
    fn invalid_inputs_cannot_enable() {
        assert_eq!(plan(&[s(2,&[]),s(2,&[])],2,16,100),Err(Invalid::Boundary));
        assert_eq!(plan(&[s(2,&[])],3,16,100),Err(Invalid::Boundary));
        let mut bad=a(1,true);bad.end=0;
        assert_eq!(plan(&[s(1,&[bad])],1,16,100),Err(Invalid::AccessRange));
    }
}
