mod watch { pub(crate) const PAGE: usize = 64 << 10; }
fn watched_spans(start: usize, size: usize, pages: &[(usize, u64)]) -> Option<Vec<std::ops::Range<u64>>> {
    let end = start.checked_add(size)?;
    let mut spans: Vec<std::ops::Range<u64>> = Vec::new();
    let mut previous = None;
    for &(page, _) in pages {
        if previous.is_some_and(|p| page < p) {
            return None;
        }
        previous = Some(page);
        let from = page.checked_mul(crate::watch::PAGE)?;
        let to = from.checked_add(crate::watch::PAGE)?;
        let (from, to) = (from.max(start), to.min(end));
        if from >= to {
            continue;
        }
        let span = (from - start) as u64..(to - start) as u64;
        if let Some(last) = spans.last_mut()
            && span.start <= last.end
        {
            last.end = last.end.max(span.end);
        } else {
            spans.push(span);
        }
    }
    Some(spans)
}

#[cfg(test)]
mod dirty_mip_watch_tests {
    use super::watched_spans;
    use crate::watch::PAGE;

    #[test]
    fn watched_pages_clip_and_merge_at_unaligned_resource_boundaries() {
        let start = PAGE - 7;
        let size = PAGE + 19;
        assert_eq!(watched_spans(start, size, &[(0, 3), (1, 5), (2, 7)]), Some(vec![0..size as u64]));
        assert_eq!(watched_spans(start, size, &[(1, 5)]), Some(vec![7..(7 + PAGE) as u64]));
        assert_eq!(watched_spans(start, size, &[(0, 3), (2, 7)]), Some(vec![0..7, (7 + PAGE) as u64..size as u64]));
        assert_eq!(watched_spans(start, size, &[(3, 8)]), Some(Vec::new()));
        assert_eq!(watched_spans(start, size, &[(1, 4), (1, 5)]), Some(vec![7..(7 + PAGE) as u64]));
    }

    #[test]
    fn invalid_page_order_or_address_overflow_requires_full_refresh() {
        assert_eq!(watched_spans(0, 3 * PAGE, &[(2, 1), (0, 2)]), None);
        assert_eq!(watched_spans(usize::MAX - 1, 3, &[]), None);
        assert_eq!(watched_spans(0, PAGE, &[(usize::MAX / PAGE + 1, 1)]), None);
        assert_eq!(watched_spans(0, PAGE, &[(usize::MAX / PAGE, 1)]), None);
    }
}

