use super::*;
use crate::identity::{now, BAD, DOWN};
use kameo::{
    actor::{ActorRef, Spawn},
    error::SendError,
    message::{Context, Message},
    Actor,
};
use mongodb::{
    bson::{self, doc, Document},
    options::{
        Acknowledgment, CollectionOptions, ReadConcern, ReadPreference, SelectionCriteria,
        WriteConcern,
    },
    Collection, Database,
};
use redis::{aio::ConnectionManager, streams::StreamRangeReply};
use serde::{Deserialize, Serialize};
use tokio::sync::{watch, OnceCell};

const LIMIT: usize = 10_000;
const PAGE: usize = 256;
const IDLE: Duration = Duration::from_secs(5);

// XTRIM may remove every entry. Redis still retains last-generated-id.
// Compare the entire ID as a string so the sequence never loses precision in Lua.
const HEAD: &str = r#"
local last = '0-0'
if redis.call('EXISTS', KEYS[1]) == 1 then
    local info = redis.call('XINFO', 'STREAM', KEYS[1])
    for i = 1, #info, 2 do
        if info[i] == 'last-generated-id' then last = info[i+1]; break end
    end
end
"#;
const APPEND: &str = r#"
if last ~= ARGV[1] then return 0 end
if tonumber(ARGV[5]) <= tonumber(redis.call('TIME')[1]) then return -1 end
redis.call('XADD', KEYS[1], ARGV[2], 'type', 'AssertionClaimed', 'id', ARGV[3],
           'at', ARGV[4], 'expires', ARGV[5])
return 1
"#;

struct ClaimAssertion {
    id: String,
    expires: u64,
}

struct AssertionClaimed {
    id: String,
    at: u64,
    expires: u64,
}

#[derive(Default)]
struct Projection {
    revision: u64,
    clock: u64,
    active: HashMap<String, u64>,
}

impl Projection {
    fn decide(&self, claim: &ClaimAssertion) -> Result<AssertionClaimed> {
        let at = now().max(self.clock);
        if claim.expires <= at || self.active.get(&claim.id).is_some_and(|exp| *exp > at) {
            return Err(BAD);
        }
        if self.active.len() >= LIMIT
            && self.active.values().filter(|exp| **exp > at).count() >= LIMIT
        {
            return Err(DOWN);
        }
        Ok(AssertionClaimed {
            id: claim.id.clone(),
            at,
            expires: claim.expires,
        })
    }

    // Both confirmed appends and replay use the same event timestamp and fold.
    fn apply(&mut self, revision: u64, event: AssertionClaimed) -> Result<()> {
        if self.revision.checked_add(1) != Some(revision)
            || event.at < self.clock
            || event.expires <= event.at
        {
            return Err(DOWN);
        }
        if self.clock != event.at {
            self.active.retain(|_, expiry| *expiry > event.at);
            self.clock = event.at;
        }
        self.active.insert(event.id, event.expires);
        self.revision = revision;
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
struct Snapshot {
    through: u64,
    clock: u64,
    // IDs can contain dots and dollar signs. Store them as values, not BSON keys.
    active: Vec<(String, u64)>,
}

#[derive(Clone)]
struct Journal {
    redis: redis::Client,
    conn: Arc<OnceCell<ConnectionManager>>,
    snapshots: Collection<Document>,
    key: String,
    prune: bool,
    aof_replicas: u32,
}

fn revision(id: &str) -> Result<u64> {
    id.strip_suffix("-0")
        .and_then(|s| s.parse().ok())
        .ok_or(DOWN)
}

impl Journal {
    fn new(
        db: &Database,
        stream: &str,
        env: &Settings,
    ) -> std::result::Result<Self, Box<dyn Error>> {
        let url = env
            .get("REDIS_URL")
            .map_or("redis://127.0.0.1:26379/", String::as_str);
        let redis = redis::Client::open(url).map_err(|_| "invalid REDIS_URL")?;
        let prune = env
            .get("NYXID_REPLAY_PRUNE_LOGS")
            .map_or(Ok(false), |s| s.parse())?;
        let aof_replicas = env
            .get("NYXID_REPLAY_AOF_REPLICAS")
            .map_or(Ok(0), |s| s.parse())?;
        let options = CollectionOptions::builder()
            .write_concern(
                WriteConcern::builder()
                    .w(Acknowledgment::Majority)
                    .journal(true)
                    .w_timeout(Duration::from_secs(4))
                    .build(),
            )
            .read_concern(ReadConcern::majority())
            .selection_criteria(SelectionCriteria::ReadPreference(ReadPreference::Primary))
            .build();
        let key = format!("chrono:replay:v1:{}:{}", db.name(), stream);
        Ok(Self {
            redis,
            conn: Arc::new(OnceCell::new()),
            snapshots: db.collection_with_options("nyxReplaySnapshots", options),
            key,
            prune,
            aof_replicas,
        })
    }

    async fn connection(&self) -> Result<ConnectionManager> {
        self.conn
            .get_or_try_init(|| async {
                let config = redis::aio::ConnectionManagerConfig::new()
                    .set_number_of_retries(1)
                    .set_connection_timeout(Some(Duration::from_secs(2)))
                    .set_response_timeout(Some(Duration::from_secs(5)));
                self.redis
                    .get_connection_manager_with_config(config)
                    .await
                    .map_err(|_| DOWN)
            })
            .await
            .cloned()
    }

    async fn head(&self, conn: &mut ConnectionManager) -> Result<u64> {
        let id: String = redis::cmd("EVAL")
            .arg(format!("{HEAD}return last"))
            .arg(1)
            .arg(&self.key)
            .query_async(conn)
            .await
            .map_err(|_| DOWN)?;
        revision(&id)
    }

    async fn append(&self, expected: u64, event: &AssertionClaimed) -> Result<bool> {
        let next = expected.checked_add(1).ok_or(DOWN)?;
        let mut conn = self.connection().await?;
        // One pipeline uses one physical connection. WAITAOF acknowledges that
        // connection's writes even if other API replicas are also appending.
        let (result, (local, replicas)): (i64, (u32, u32)) = redis::pipe()
            .cmd("EVAL")
            .arg(format!("{HEAD}{APPEND}"))
            .arg(1)
            .arg(&self.key)
            .arg(format!("{expected}-0"))
            .arg(format!("{next}-0"))
            .arg(&event.id)
            .arg(event.at)
            .arg(event.expires)
            .cmd("WAITAOF")
            .arg(1)
            .arg(self.aof_replicas)
            .arg(3000)
            .query_async(&mut conn)
            .await
            .map_err(|_| DOWN)?;
        match result {
            -1 => Err(BAD),
            0 => Ok(false),
            1 if local == 1 && replicas >= self.aof_replicas => Ok(true),
            _ => Err(DOWN),
        }
    }

    async fn restore(&self) -> Result<(Projection, u64)> {
        let mut state = Projection::default();
        if let Some(doc) = self.snapshots.find_one(doc! {"_id":&self.key}).await? {
            let snap: Snapshot = bson::deserialize_from_document(doc).map_err(|_| DOWN)?;
            state = Projection {
                revision: snap.through,
                clock: snap.clock,
                active: snap.active.into_iter().collect(),
            };
        }
        let checkpoint = state.revision;
        if !self.catch_up(&mut state).await? {
            return Err(DOWN);
        }
        Ok((state, checkpoint))
    }

    // A replica already holding a projection reads only concurrent appends.
    // A pruned prefix requires a newer MongoDB snapshot.
    async fn catch_up(&self, state: &mut Projection) -> Result<bool> {
        let mut conn = self.connection().await?;
        let end = self.head(&mut conn).await?;
        if end < state.revision {
            return Err(DOWN);
        }
        while state.revision < end {
            let page: StreamRangeReply = redis::cmd("XRANGE")
                .arg(&self.key)
                .arg(format!("({}-0", state.revision))
                .arg(format!("{end}-0"))
                .arg("COUNT")
                .arg(PAGE)
                .query_async(&mut conn)
                .await
                .map_err(|_| DOWN)?;
            if page.ids.is_empty() {
                return Ok(false);
            }
            if revision(&page.ids[0].id)? != state.revision + 1 {
                return Ok(false);
            }
            for entry in page.ids {
                if entry.get::<String>("type").as_deref() != Some("AssertionClaimed") {
                    return Err(DOWN);
                }
                state.apply(
                    revision(&entry.id)?,
                    AssertionClaimed {
                        id: entry.get("id").ok_or(DOWN)?,
                        at: entry.get("at").ok_or(DOWN)?,
                        expires: entry.get("expires").ok_or(DOWN)?,
                    },
                )?;
            }
        }
        Ok(true)
    }

    async fn checkpoint(&self) -> Result<bool> {
        let (state, previous) = self.restore().await?;
        if state.revision == 0 {
            return Ok(false);
        }
        if state.revision > previous {
            let snap = Snapshot {
                through: state.revision,
                clock: state.clock,
                active: state.active.into_iter().collect(),
            };
            let mut document = bson::serialize_to_document(&snap).map_err(|_| DOWN)?;
            document.insert("_id", &self.key);
            // A slower replica cannot replace a more recent snapshot.
            let update = doc! {"$replaceWith":{"$cond":[
                {"$lt":[{"$ifNull":["$through",0]},state.revision as i64]},
                {"$literal":document},"$$ROOT"
            ]}};
            self.snapshots
                .update_one(doc! {"_id":&self.key}, vec![update])
                .upsert(true)
                .await?;
        }
        if self.prune {
            // Exact MINID removes only IDs strictly below this exclusive bound.
            let mut conn = self.connection().await?;
            let prefix: StreamRangeReply = redis::cmd("XRANGE")
                .arg(&self.key)
                .arg("-")
                .arg(format!("{}-0", state.revision))
                .arg("COUNT")
                .arg(PAGE + 1)
                .query_async(&mut conn)
                .await
                .map_err(|_| DOWN)?;
            let boundary = prefix
                .ids
                .get(PAGE)
                .map(|e| e.id.clone())
                .unwrap_or_else(|| format!("{}-1", state.revision));
            redis::cmd("XTRIM")
                .arg(&self.key)
                .arg("MINID")
                .arg("=")
                .arg(boundary)
                .query_async::<u64>(&mut conn)
                .await
                .map_err(|_| DOWN)?;
            return Ok(prefix.ids.len() > PAGE);
        }
        Ok(false)
    }

    async fn maintain(self, mut activity: watch::Receiver<()>) {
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
            match self.checkpoint().await {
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
}

#[derive(Actor)]
pub struct ReplayGuard {
    journal: Journal,
    state: Option<Projection>,
    activity: watch::Sender<()>,
}

impl ReplayGuard {
    pub fn start(
        db: &Database,
        stream: &str,
        env: &Settings,
    ) -> std::result::Result<ActorRef<Self>, Box<dyn Error>> {
        let journal = Journal::new(db, stream, env)?;
        let (activity, receiver) = watch::channel(());
        tokio::spawn(journal.clone().maintain(receiver));
        Ok(Self::spawn(Self {
            journal,
            state: None,
            activity,
        }))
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
                self.state = Some(self.journal.restore().await?.0);
            }
            let state = self.state.as_mut().unwrap();
            let event = state.decide(claim)?;
            if self.journal.append(state.revision, &event).await? {
                state.apply(state.revision + 1, event)?;
                return if claim.expires > now() {
                    Ok(())
                } else {
                    Err(BAD)
                };
            }
            if !self.journal.catch_up(state).await? {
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

    fn event(n: u64, at: u64) -> AssertionClaimed {
        AssertionClaimed {
            id: n.to_string(),
            at,
            expires: at + 60,
        }
    }

    #[test]
    fn projection_requires_contiguous_events_and_bounds_live_ids() {
        let at = now();
        let mut p = Projection::default();
        assert!(p.apply(2, event(2, at)).is_err());
        for n in 1..=LIMIT as u64 {
            p.apply(n, event(n, at)).unwrap();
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
        p.apply(LIMIT as u64 + 1, event(0, at + 61)).unwrap();
        assert_eq!(p.active.len(), 1);
    }

    #[tokio::test]
    #[ignore = "requires TEST_MONGODB_URI and TEST_REDIS_URL"]
    async fn snapshots_replay_and_trim_only_confirmed_prefix() {
        let mongo = mongodb::Client::with_uri_str(std::env::var("TEST_MONGODB_URI").unwrap())
            .await
            .unwrap();
        let db = mongo.database(&format!("test_replay_{}", bson::oid::ObjectId::new()));
        let env = Settings::from([("REDIS_URL".into(), std::env::var("TEST_REDIS_URL").unwrap())]);
        let keep = Journal::new(&db, "test", &env).unwrap();
        let mut prune = keep.clone();
        prune.prune = true;
        let at = now();
        // A write can reach the primary while the requested replica fsync
        // times out. Return 503 and reload; never authorize an uncertain claim.
        let mut unavailable = Journal::new(&db, "insufficient-replicas", &env).unwrap();
        unavailable.aof_replicas = 1;
        let (activity, _receiver) = watch::channel(());
        let mut guard = ReplayGuard {
            journal: unavailable.clone(),
            state: None,
            activity,
        };
        let command = ClaimAssertion {
            id: "uncertain".into(),
            expires: at + 60,
        };
        assert!(matches!(
            guard.record(&command).await,
            Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, _))
        ));
        assert!(guard.state.as_ref().unwrap().active.is_empty());
        assert!(unavailable
            .restore()
            .await
            .unwrap()
            .0
            .active
            .contains_key("uncertain"));
        let mut failure_conn = unavailable.connection().await.unwrap();
        redis::cmd("DEL")
            .arg(&unavailable.key)
            .query_async::<u64>(&mut failure_conn)
            .await
            .unwrap();
        // Populate more than one XRANGE page. This models a process that
        // exits after append and before the event reaches its in-memory state.
        for n in 0..=PAGE as u64 {
            assert!(keep.append(n, &event(n, at)).await.unwrap());
        }
        let mut conn = keep.connection().await.unwrap();
        let len = |mut c: ConnectionManager, key: String| async move {
            redis::cmd("XLEN")
                .arg(key)
                .query_async::<u64>(&mut c)
                .await
                .unwrap()
        };
        keep.checkpoint().await.unwrap();
        assert_eq!(len(conn.clone(), keep.key.clone()).await, PAGE as u64 + 1);
        let first = keep.restore().await.unwrap();
        assert_eq!(first.0.active.len(), PAGE + 1);
        assert_eq!(first.1, PAGE as u64 + 1);
        assert!(prune.append(first.1, &event(400, at)).await.unwrap());
        db.run_command(doc! {"collMod":"nyxReplaySnapshots","validator":{"through":{"$lt":0}}})
            .await
            .unwrap();
        assert!(prune.checkpoint().await.is_err());
        assert_eq!(len(conn.clone(), keep.key.clone()).await, PAGE as u64 + 2);
        db.run_command(doc! {"collMod":"nyxReplaySnapshots","validator":{}})
            .await
            .unwrap();
        assert!(prune.checkpoint().await.unwrap());
        assert_eq!(len(conn.clone(), keep.key.clone()).await, 2);
        assert!(!prune.checkpoint().await.unwrap());
        assert_eq!(len(conn.clone(), keep.key.clone()).await, 0);
        let (restored, through) = prune.restore().await.unwrap();
        assert!(restored.active.contains_key("400"));
        assert!(prune.append(through, &event(500, at)).await.unwrap());
        assert!(!prune.append(first.1, &event(600, at)).await.unwrap());
        assert!(prune.restore().await.unwrap().0.active.contains_key("500"));
        let cfg = Settings::from([
            ("NYXID_REPLAY_PRUNE_LOGS".into(), "true".into()),
            ("REDIS_URL".into(), env["REDIS_URL"].clone()),
        ]);
        let actor = ReplayGuard::start(&db, "test", &cfg).unwrap();
        assert!(matches!(
            ReplayGuard::claim(&actor, "500", at + 60).await,
            Err(ApiError(StatusCode::UNAUTHORIZED, _))
        ));
        ReplayGuard::claim(&actor, "idle", at + 60).await.unwrap();
        tokio::time::sleep(IDLE + Duration::from_secs(1)).await;
        assert_eq!(len(conn.clone(), keep.key.clone()).await, 0);
        let (after, watermark) = prune.restore().await.unwrap();
        assert!(after.active.contains_key("idle"));
        assert_eq!(watermark, through + 2);
        drop(actor);
        // A higher head cannot hide a missing event after the latest snapshot.
        assert!(prune
            .append(watermark, &event(700, after.clock))
            .await
            .unwrap());
        assert!(prune
            .append(watermark + 1, &event(701, after.clock))
            .await
            .unwrap());
        redis::cmd("XDEL")
            .arg(&keep.key)
            .arg(format!("{}-0", watermark + 1))
            .query_async::<u64>(&mut conn)
            .await
            .unwrap();
        assert!(prune.restore().await.is_err());
        assert!(prune.checkpoint().await.is_err());
        assert_eq!(len(conn.clone(), keep.key.clone()).await, 1);
        redis::cmd("DEL")
            .arg(&keep.key)
            .query_async::<u64>(&mut conn)
            .await
            .unwrap();
        assert!(prune.restore().await.is_err());
        db.drop().await.unwrap();
    }
}
