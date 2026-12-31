#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Use the event clock if the system clock has moved backwards.
#[cfg_attr(verus_keep_ghost, verus_spec(at => ensures
    at >= now, at >= previous, at == now || at == previous,
))]
pub fn claim_clock(now: u64, previous: u64) -> u64 {
    if now > previous {
        now
    } else {
        previous
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec)]
pub const CLAIM_LIMIT: usize = 10_000;

#[cfg_attr(verus_keep_ghost, verus_spec(room => ensures
    room == (live as int + 1 <= 10_000),
))]
pub fn room_for_claim(live: usize) -> bool {
    live < CLAIM_LIMIT
}

#[cfg_attr(verus_keep_ghost, verus_spec(live => ensures
    live == (expires > clock),
))]
pub fn live_at(expires: u64, clock: u64) -> bool {
    expires > clock
}

pub enum SocketEvent {
    Pong,
    Ping,
    Other,
    Tick,
}
pub enum SocketStep {
    Wait(bool),
    SendPing,
    Close,
}

/// A heartbeat requires a pong before the next tick. Client pings do not acknowledge it.
#[cfg_attr(verus_keep_ghost, verus_spec(step => ensures
    (step is Close) == ((event is Other) || ((event is Tick) && awaiting_pong)),
    (step is SendPing) == ((event is Tick) && !awaiting_pong),
    (step == SocketStep::Wait(true)) == ((event is Ping) && awaiting_pong),
    (step == SocketStep::Wait(false)) == ((event is Pong) || ((event is Ping) && !awaiting_pong)),
))]
pub fn socket_step(awaiting_pong: bool, event: SocketEvent) -> SocketStep {
    match event {
        SocketEvent::Pong => SocketStep::Wait(false),
        SocketEvent::Ping => SocketStep::Wait(awaiting_pong),
        SocketEvent::Other => SocketStep::Close,
        SocketEvent::Tick if awaiting_pong => SocketStep::Close,
        SocketEvent::Tick => SocketStep::SendPing,
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(emit => ensures
    emit == (!health || status < 200 || status >= 300),
))]
pub fn record_latency(health: bool, status: u16) -> bool {
    !health || !(200..300).contains(&status)
}

/// An explicit configuration overrides the default embedded in the MongoDB URI.
#[cfg_attr(verus_keep_ghost, verus_spec(selected => ensures
    explicit.is_some() ==> selected == explicit,
    explicit.is_none() ==> selected == uri,
))]
pub fn configured_database<T>(explicit: Option<T>, uri: Option<T>) -> Option<T> {
    match explicit {
        Some(value) => Some(value),
        None => uri,
    }
}

pub enum OrganizationConfig {
    Ready,
    InvalidOrigin,
    InvalidOrganization,
}

#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    (result is InvalidOrigin) == !origin_path,
    (result is InvalidOrganization) == (origin_path && valid == Some(false)),
    (result is Ready) == (origin_path && valid != Some(false)),
))]
pub fn organization_config(origin_path: bool, valid: Option<bool>) -> OrganizationConfig {
    if !origin_path {
        OrganizationConfig::InvalidOrigin
    } else if valid == Some(false) {
        OrganizationConfig::InvalidOrganization
    } else {
        OrganizationConfig::Ready
    }
}

/// The published app configuration may disclose the service only for the hosted issuer.
#[cfg_attr(verus_keep_ghost, verus_spec(exposed => ensures
    hosted == Some(true) ==> exposed == service,
    hosted != Some(true) ==> exposed.is_none(),
))]
pub fn public_service<T>(hosted: Option<bool>, service: Option<T>) -> Option<T> {
    if hosted == Some(true) {
        service
    } else {
        None
    }
}

/// A retry may reuse its receipt only for the identical report parameters.
#[cfg_attr(verus_keep_ghost, verus_spec(ok => ensures ok == (same_range && unexpired)))]
pub fn task_replay(same_range: bool, unexpired: bool) -> bool {
    same_range && unexpired
}

#[cfg_attr(verus_keep_ghost, verus_spec(days => ensures
    (days == 0 || days == 7 || days == 30),
    (days == 0) == all, (days == 7) == (!all && week),
))]
pub fn report_days(all: bool, week: bool) -> i64 {
    if all {
        0
    } else if week {
        7
    } else {
        30
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(output => ensures
    output == (if show { Some(completed) } else { None::<bool> }),
))]
pub fn task_cost(show: bool, completed: bool) -> Option<bool> {
    if show {
        Some(completed)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(state => ensures
    (state == "pending") == approvals,
    (state == "ready") == !approvals,
))]
pub fn initial_task_state(approvals: bool) -> &'static str {
    if approvals {
        "pending"
    } else {
        "ready"
    }
}

/// Only an explicit Redis provider inherits the original local fallback.
/// Provisioning a URL never changes the selected assertion backend.
#[cfg_attr(verus_keep_ghost, verus_spec(result => ensures
    endpoint.is_some() ==> result == endpoint,
    endpoint.is_none() && redis_provider ==> result == Some(local),
    endpoint.is_none() && !redis_provider ==> result.is_none(),
))]
pub fn redis_endpoint<T>(endpoint: Option<T>, redis_provider: bool, local: T) -> Option<T> {
    match endpoint {
        Some(url) => Some(url),
        None if redis_provider => Some(local),
        None => None,
    }
}
