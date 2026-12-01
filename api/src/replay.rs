use super::*;
use crate::identity::{now, BAD, DOWN};
use crate::persistence::{Aggregate, Journal, StoreResult, Stores, Versioned};
use kameo::{
    actor::{ActorRef, Spawn},
    error::SendError,
    message::{Context, Message},
    Actor,
};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

const LIMIT: usize = 10_000;
const IDLE: Duration = Duration::from_secs(5);

struct ClaimAssertion {
    id: String,
    expires: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type")]
enum ReplayEvent {
    AssertionClaimed { id: String, at: u64, expires: u64 },
}

#[derive(Default, Serialize, Deserialize)]
struct Projection {
    clock: u64,
    active: HashMap<String, u64>,
}

impl Projection {
    fn decide(&self, claim: &ClaimAssertion) -> Result<ReplayEvent> {
        let at = now().max(self.clock);
        if claim.expires <= at || self.active.get(&claim.id).is_some_and(|exp| *exp > at) {
            return Err(BAD);
        }
        if self.active.len() >= LIMIT
            && self.active.values().filter(|exp| **exp > at).count() >= LIMIT
        {
            return Err(DOWN);
        }
        Ok(ReplayEvent::AssertionClaimed {
            id: claim.id.clone(),
            at,
            expires: claim.expires,
        })
    }
}

impl Aggregate for Projection {
    type Event = ReplayEvent;

    // Both confirmed appends and replay use the same event timestamp and fold.
    fn apply(&mut self, event: ReplayEvent) -> StoreResult<()> {
        let ReplayEvent::AssertionClaimed { id, at, expires } = event;
        if at < self.clock || expires <= at {
            return Err("invalid assertion event timestamp".into());
        }
        if self.clock != at {
            self.active.retain(|_, expiry| *expiry > at);
            self.clock = at;
        }
        self.active.insert(id, expires);
        Ok(())
    }
}

async fn maintain(journal: Journal, prune: bool, mut activity: watch::Receiver<()>) {
    let mut delay = IDLE;
    loop {
        match tokio::time::timeout(delay, activity.changed()).await {
            Ok(Ok(())) => {
                delay = IDLE;
                continue;
            }
            Ok(Err(_)) => return,
            Err(_) => {}
        }
        delay = IDLE;
        match journal.checkpoint::<Projection>(prune).await {
            Ok(true) => {}
            Ok(false) => {
                if activity.changed().await.is_err() {
                    return;
                }
            }
            Err(_) => {
                eprintln!("ReplayGuard checkpoint unavailable; retrying after idle");
                delay = Duration::from_secs(30);
            }
        }
    }
}

#[derive(Actor)]
pub struct ReplayGuard {
    journal: Journal,
    state: Option<Versioned<Projection>>,
    activity: watch::Sender<()>,
}

impl ReplayGuard {
    pub fn start(stores: Stores, prune: bool) -> ActorRef<Self> {
        let journal = Journal(stores);
        let (activity, receiver) = watch::channel(());
        tokio::spawn(maintain(journal.clone(), prune, receiver));
        Self::spawn(Self {
            journal,
            state: None,
            activity,
        })
    }
    pub async fn claim(actor: &ActorRef<Self>, id: &str, expires: u64) -> Result<()> {
        actor
            .ask(ClaimAssertion {
                id: id.into(),
                expires,
            })
            .await
            .map_err(|e| match e {
                SendError::HandlerError(reason) => reason,
                _ => DOWN,
            })
    }
    async fn record(&mut self, claim: &ClaimAssertion) -> Result<()> {
        for _ in 0..8 {
            if self.state.is_none() {
                self.state = Some(self.journal.restore().await.map_err(|_| DOWN)?.0);
            }
            let state = self.state.as_mut().unwrap();
            let event = state.state.decide(claim)?;
            if self.journal.commit(state, event).await.map_err(|_| DOWN)? {
                return if claim.expires > now() {
                    Ok(())
                } else {
                    Err(BAD)
                };
            }
            if !self.journal.catch_up(state).await.map_err(|_| DOWN)? {
                self.state = None;
            }
        }
        Err(DOWN)
    }
}
impl Message<ClaimAssertion> for ReplayGuard {
    type Reply = Result<()>;
    async fn handle(
        &mut self,
        claim: ClaimAssertion,
        _: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        self.activity.send_replace(());
        let result = self.record(&claim).await;
        if matches!(result, Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, _))) {
            self.state = None;
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(n: u64, at: u64) -> ReplayEvent {
        ReplayEvent::AssertionClaimed {
            id: n.to_string(),
            at,
            expires: at + 60,
        }
    }

    #[test]
    fn projection_expires_and_bounds_live_ids() {
        let at = now();
        let mut p = Projection::default();
        for n in 1..=LIMIT as u64 {
            p.apply(event(n, at)).unwrap();
        }
        let cmd = |id: &str| ClaimAssertion {
            id: id.into(),
            expires: at + 60,
        };
        assert!(matches!(
            p.decide(&cmd("1")),
            Err(ApiError(StatusCode::UNAUTHORIZED, _))
        ));
        assert!(matches!(
            p.decide(&cmd("fresh")),
            Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, _))
        ));
        p.apply(event(0, at + 61)).unwrap();
        assert_eq!(p.active.len(), 1);
    }
    #[tokio::test]
    #[ignore = "requires TEST_MONGODB_URI"]
    async fn idle_guard_snapshots_prunes_and_rejects_replay_after_restart() {
        let client = mongodb::Client::with_uri_str(std::env::var("TEST_MONGODB_URI").unwrap())
            .await
            .unwrap();
        let db = client.database(&format!(
            "test_idle_{}",
            mongodb::bson::oid::ObjectId::new()
        ));
        let stores = crate::persistence::providers(&db, "idle", &Settings::new()).unwrap();
        let actor = ReplayGuard::start(stores.clone(), true);
        let expires = now() + 60;
        ReplayGuard::claim(&actor, "claimed", expires)
            .await
            .unwrap();
        tokio::time::sleep(IDLE + Duration::from_secs(1)).await;
        assert_eq!(stores.states.load().await.unwrap().unwrap().revision, 1);
        assert!(stores.events.read(0, 1).await.unwrap().is_empty());
        drop(actor);
        let restarted = ReplayGuard::start(stores, true);
        assert!(matches!(
            ReplayGuard::claim(&restarted, "claimed", expires).await,
            Err(ApiError(StatusCode::UNAUTHORIZED, _))
        ));
        drop(restarted);
        db.drop().await.unwrap();
    }
}
