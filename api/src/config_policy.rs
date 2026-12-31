//! Deployment decisions after the JSON and environment values have been parsed.
#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_spec(ok =>
    ensures ok <==> length >= 1 && length <= 80 && !control,
))]
pub fn name(length: usize, control: bool) -> bool {
    (1..=80).contains(&length) && !control
}

#[cfg_attr(verus_keep_ghost, verus_spec(enabled =>
    ensures enabled <==> configured != Some(false),
))]
pub fn assistant(configured: Option<bool>) -> bool {
    configured.unwrap_or(true)
}

pub enum Service {
    Direct,
    Catalog,
    Incomplete,
    Invalid,
}

#[cfg_attr(verus_keep_ghost, verus_spec(mode =>
    ensures
        (mode matches Service::Direct) <==> !slug && !id,
        (mode matches Service::Incomplete) <==> (slug || id) && !(primary && slug && id),
        (mode matches Service::Invalid) <==> primary && slug && id && !(valid_slug && valid_id),
        (mode matches Service::Catalog) <==> primary && slug && id && valid_slug && valid_id,
))]
pub fn service(primary: bool, slug: bool, id: bool, valid_slug: bool, valid_id: bool) -> Service {
    if !slug && !id {
        Service::Direct
    } else if !primary || !slug || !id {
        Service::Incomplete
    } else if !valid_slug || !valid_id {
        Service::Invalid
    } else {
        Service::Catalog
    }
}

/// Both identifiers allow lower-case letters, decimal digits and hyphens.
/// A permission namespace starts with a letter; a catalog slug may start with a digit.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (1 <= bytes.len() <= (if namespace { 64int } else { 128int })
        && (if namespace { 97 <= bytes@[0] <= 122 } else { bytes@[0] != 45 })
        && forall|i: int| 0 <= i < bytes.len() ==>
            (97 <= #[trigger] bytes@[i] <= 122 || 48 <= bytes@[i] <= 57 || bytes@[i] == 45)),
))]
pub fn valid_identifier(bytes: &[u8], namespace: bool) -> bool {
    let limit = if namespace { 64 } else { 128 };
    if bytes.is_empty() || bytes.len() > limit {
        return false;
    }
    let starts_correctly = if namespace {
        (97..=122).contains(&bytes[0])
    } else {
        bytes[0] != 45
    };
    if !starts_correctly {
        return false;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= bytes.len(), forall|j: int| 0 <= j < i ==>
            (97 <= #[trigger] bytes@[j] <= 122 || 48 <= bytes@[j] <= 57 || bytes@[j] == 45),
        decreases bytes.len() - i,
    ))]
    while i < bytes.len() {
        let byte = bytes[i];
        if !((97..=122).contains(&byte) || (48..=57).contains(&byte) || byte == 45) {
            return false;
        }
        i += 1;
    }
    true
}

/// OpenAPI schemes in one alternative are conjunctive. NyxID discovery accepts
/// anonymous access and the lone NyxID proxy scheme with an empty scope array.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (schemes == 0 || (schemes == 1 && empty_proxy_scopes)),
))]
pub fn nyxid_security_alternative(schemes: usize, empty_proxy_scopes: bool) -> bool {
    schemes == 0 || (schemes == 1 && empty_proxy_scopes)
}

#[cfg_attr(verus_keep_ghost, verus_spec(visible => ensures
    visible == (alternatives == 0 || supported > 0),
))]
pub fn discoverable_operation(alternatives: usize, supported: usize) -> bool {
    alternatives == 0 || supported > 0
}

#[cfg_attr(verus_keep_ghost, verus_spec(show => ensures
    show == (notifications || activity),
))]
pub fn activity_metadata(notifications: bool, activity: bool) -> bool {
    notifications || activity
}

/// A subfeature is valid only with its parent and a fixed deployment tenant.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures
    ok == (if tasks { organization } else { !approvals && !costs }),
))]
pub fn task_configuration(tasks: bool, approvals: bool, costs: bool, organization: bool) -> bool {
    if tasks {
        organization
    } else {
        !approvals && !costs
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(show => ensures show == (tasks == Some(true))))]
pub fn task_module(tasks: Option<bool>) -> bool {
    tasks.unwrap_or(false)
}
