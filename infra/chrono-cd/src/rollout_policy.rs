#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (api && (ready != total || ready != actual))))]
pub fn pending(actual: i64, api: bool, ready: i64, total: i64) -> bool {
    api && (ready != total || ready != actual)
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == ((cpu && absent) || (metric && keda))))]
pub fn engine_matches(cpu: bool, absent: bool, metric: bool, keda: bool) -> bool {
    (cpu && absent) || (metric && keda)
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (found && engine_matches
    && bounds_match && 1 <= minimum <= desired <= maximum <= 2_147_483_647)))]
pub fn autoscaler_target(
    found: bool,
    engine_matches: bool,
    bounds_match: bool,
    minimum: i64,
    desired: i64,
    maximum: i64,
) -> bool {
    found
        && engine_matches
        && bounds_match
        && minimum >= 1
        && minimum <= desired
        && desired <= maximum
        && maximum <= 2_147_483_647
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (1 <= expected <= actual
    && (!fixed || expected == actual))))]
pub fn capacity(fixed: bool, expected: i64, actual: i64) -> bool {
    expected >= 1 && actual >= expected && (!fixed || expected == actual)
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (image && (!organization || binding))))]
pub fn service_matches(image: bool, organization: bool, binding: bool) -> bool {
    image && (!organization || binding)
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (n > 0 && n <= 9_007_199_254_740_991 && canonical)))]
pub fn recovery_generation(n: i64, canonical: bool) -> bool {
    n > 0 && n <= 9_007_199_254_740_991 && canonical
}
