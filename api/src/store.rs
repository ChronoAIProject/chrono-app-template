use super::*;
use mongodb::{
    bson::{doc, Document},
    error::{ErrorKind, WriteFailure},
    options::{
        Acknowledgment, ClientOptions, CollectionOptions, IndexOptions, ReadConcern, WriteConcern,
    },
    Client, Collection, Database, IndexModel,
};
use tokio::sync::OnceCell;

// verus-boundary d89b448e858773aeda92112d59bda7623a872c412bbb974abd83fda22217d273 Decodes the MongoDB duplicate-key code from the driver's command and write error variants.
pub(crate) fn duplicate_key(error: &mongodb::error::Error) -> bool {
    match error.kind.as_ref() {
        ErrorKind::Command(error) => error.code == 11000,
        ErrorKind::Write(WriteFailure::WriteError(error)) => error.code == 11000,
        _ => false,
    }
}

pub struct Store {
    pub db: Database,
    threads: OnceCell<Collection<Document>>,
    grants: OnceCell<Collection<Document>>,
}
impl Store {
    // verus-boundary 57b4dbe1ad34ccdb033a6538d4eef66e07bfb6e025d486b783f3484ba841d29c Obtains a MongoDB collection using majority read concern and journaled majority write concern.
    pub(crate) fn durable_collection(&self, name: &str) -> Collection<Document> {
        let concern = WriteConcern::builder()
            .w(Acknowledgment::Majority)
            .journal(true)
            .build();
        self.db.collection_with_options(
            name,
            CollectionOptions::builder()
                .write_concern(concern)
                .read_concern(ReadConcern::majority())
                .build(),
        )
    }
    // verus-boundary 45b06355e57e2b63030db1cde6d78957efd1e8c4119ec3e7f77cd0a4bfcebed3 Parses MongoDB options, configures the driver and uses configured_database to select the explicit or URI database before applying the app default.
    pub async fn new(env: &Settings) -> std::result::Result<Self, Box<dyn Error>> {
        let mut opts = ClientOptions::parse(
            env.get("MONGODB_URI")
                .map(String::as_str)
                .unwrap_or("mongodb://127.0.0.1:27018/chrono_app"),
        )
        .await?;
        opts.server_selection_timeout = Some(Duration::from_millis(3500));
        opts.max_pool_size = Some(8);
        opts.max_idle_time = Some(Duration::from_secs(60));
        let client = Client::with_options(opts)?;
        let configured = env
            .get("MONGODB_DATABASE")
            .map(|name| client.database(name));
        let db = crate::runtime_policy::configured_database(configured, client.default_database())
            .unwrap_or_else(|| client.database("chrono_app"));
        Ok(Self {
            db,
            threads: OnceCell::new(),
            grants: OnceCell::new(),
        })
    }
    // verus-boundary 150855d4ae9a63b0b484c63ad8481325a1cb12815a6b880cdd119d3eca2dd3d0 Initializes the MongoDB thread collection and its two feed indexes through OnceCell.
    pub async fn threads(&self) -> Result<&Collection<Document>> {
        self.threads
            .get_or_try_init(|| async {
                let coll = self.db.collection("discussionThreads");
                let indexes = [
                    ("public_feed", doc! {"visibility":1,"_id":-1}),
                    ("owner_feed", doc! {"ownerType":1,"ownerId":1,"_id":-1}),
                ]
                .map(|(name, keys)| {
                    IndexModel::builder()
                        .keys(keys)
                        .options(IndexOptions::builder().name(name.to_owned()).build())
                        .build()
                });
                coll.create_indexes(indexes).await?;
                Ok(coll)
            })
            .await
    }
    // verus-boundary ea767519869b8024ca3d0c839e34cc7103ebfa142dd1a30b3db9fdb3231a19ca Initializes the MongoDB grants collection and its expiresAt TTL index through OnceCell.
    pub async fn grants(&self) -> Result<&Collection<Document>> {
        self.grants
            .get_or_try_init(|| async {
                let coll = self.db.collection("discussionOAuthGrants");
                coll.create_index(
                    IndexModel::builder()
                        .keys(doc! {"expiresAt":1})
                        .options(IndexOptions::builder().expire_after(Duration::ZERO).build())
                        .build(),
                )
                .await?;
                Ok(coll)
            })
            .await
    }
}
