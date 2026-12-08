//! Review artifact for the quarantined r6-m1 candidate, not production code.
//! The production mirror_siblings body is copied unchanged. Only view/table
//! adapters are stubbed. This test passes when it reproduces the observed
//! corruption; it is deliberately NOT a correctness acceptance test.

use std::collections::BTreeMap;
use std::sync::{Arc,Mutex,MutexGuard};
use std::sync::atomic::Ordering;
struct Shadow { start:u64, len:u64, data:*mut u8, home_section:usize, card:Option<()> }
unsafe impl Send for Shadow {}
unsafe impl Sync for Shadow {}
struct Entry { shadow:Option<Arc<Shadow>> }
struct State { map:BTreeMap<u64,Entry> }
static STATE:Mutex<State>=Mutex::new(State { map:BTreeMap::new() });
fn buffers_read()->MutexGuard<'static,State> { STATE.lock().unwrap() }
impl State { fn find(&self,a:u64,b:u64)->Option<u64> { self.map.iter().find_map(|(&k,e)| { let s=e.shadow.as_ref()?; (s.start<=a && b<=s.start+s.len).then_some(k) }) } }
mod inplace { pub fn visit_view_pairs(_a:usize,_b:usize,mut visit:impl FnMut(usize,usize)) { visit(0x10000,0x20000); } }
mod section_card { use std::sync::atomic::AtomicU64; pub const ST_MIRRORED:usize=0; pub static STATS:[AtomicU64;1]=[AtomicU64::new(0)]; }
impl Shadow {
    fn mirror_siblings(&self, ranges: &[(usize, usize)]) {
        let start = self.start as usize;
        let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
        for &(lo, hi) in ranges {
            let (a, b) = (start + lo, start + hi);
            crate::inplace::visit_view_pairs(a, b, |page, other| {
                let (from, to) = (a.max(page), b.min(page + (64 << 10)));
                if from < to {
                    pairs.push((from, other + (from - page), to - from));
                }
            });
        }
        if pairs.is_empty() {
            return;
        }
        let state = buffers_read();
        for (ours, theirs, len) in pairs {
            let Some(sibling) = state.find(theirs as u64, (theirs + len) as u64).and_then(|k| state.map.get(&k)).and_then(|e| e.shadow.as_ref())
            else {
                continue;
            };
            let (s_start, s_end) = (sibling.start as usize, (sibling.start + sibling.len) as usize);
            if sibling.home_section != self.home_section || sibling.card.is_none() || theirs < s_start || theirs + len > s_end {
                continue;
            }
            unsafe { std::ptr::copy(self.data.add(ours - start), sibling.data.add(theirs - s_start), len) };
            crate::section_card::STATS[crate::section_card::ST_MIRRORED].fetch_add(len as u64, Ordering::Relaxed);
        }
    }

}
#[test]
fn quarantined_m1_overwrites_sibling_cpu_byte_outside_gpu_delta() {
    let mut source=vec![0x19;4096];
    let mut sibling=vec![0x19;4096];
    source[..4].fill(0x44); // only these bytes changed in the landed GPU output
    sibling[128]=0x91; // independently refreshed CPU byte, pending sibling upload
    let source=Shadow { start:0x10000,len:4096,data:source.as_mut_ptr(),home_section:7,card:Some(()) };
    let alias=Arc::new(Shadow { start:0x20000,len:4096,data:sibling.as_mut_ptr(),home_section:7,card:Some(()) });
    STATE.lock().unwrap().map.insert(0x20000,Entry { shadow:Some(alias) });
    // land_card appends the entire original (lo,hi) once any byte is merged.
    source.mirror_siblings(&[(0,4096)]);
    assert_eq!(sibling[0],0x44);
    assert_eq!(sibling[128],0x19,"counterexample: quarantined M1 overwrites the newer CPU byte with stale producer data");
    assert_ne!(sibling[128],0x91,"this fixture confirms corruption, not correctness");
}
