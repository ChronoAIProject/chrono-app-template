#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == ((fixed && actual > expected) || (api && (ready != total || ready != actual)))))]
pub fn pending(fixed: bool, expected: i64, actual: i64, api: bool, ready: i64, total: i64) -> bool {
    (fixed && actual > expected) || (api && (ready != total || ready != actual))
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (!fixed || expected == actual)))]
pub fn capacity(fixed: bool, expected: i64, actual: i64) -> bool {
    !fixed || expected == actual
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (image && (!organization || binding))))]
pub fn service_matches(image: bool, organization: bool, binding: bool) -> bool {
    image && (!organization || binding)
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (n > 0 && n <= 9_007_199_254_740_991 && canonical)))]
pub fn recovery_generation(n: i64, canonical: bool) -> bool {
    n > 0 && n <= 9_007_199_254_740_991 && canonical
}
