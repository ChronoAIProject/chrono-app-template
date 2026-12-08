use super::{App, Response, State};
use axum::extract::ws::{Message as Frame, WebSocket, WebSocketUpgrade};
use kameo::{
    actor::{ActorRef, Spawn},
    message::{Context, Message},
    Actor, Reply,
};
use std::time::Duration;
use tokio::{sync::watch, time};

#[derive(Actor)]
pub(super) struct Presence {
    connections: watch::Sender<usize>,
}

impl Presence {
    pub(super) fn start() -> ActorRef<Self> {
        Self::spawn(Self {
            connections: watch::Sender::new(0),
        })
    }

    fn publish(&self) {
        self.connections
            .send_replace(self.connections.receiver_count());
    }
}

struct Join;
#[derive(Reply)]
struct Subscription(watch::Receiver<usize>);
struct Leave(Subscription);

impl Message<Join> for Presence {
    type Reply = Subscription;
    async fn handle(&mut self, _: Join, _: &mut Context<Self, Self::Reply>) -> Self::Reply {
        let subscription = Subscription(self.connections.subscribe());
        self.publish();
        subscription
    }
}

impl Message<Leave> for Presence {
    type Reply = ();
    async fn handle(&mut self, leave: Leave, _: &mut Context<Self, Self::Reply>) {
        drop(leave.0);
        self.publish();
    }
}

pub(super) async fn upgrade(State(app): State<App>, upgrade: WebSocketUpgrade) -> Response {
    let actor = app.presence.clone();
    upgrade
        .max_message_size(1024)
        .max_frame_size(1024)
        .on_upgrade(move |socket| async move {
            if let Ok(mut subscription) = actor.ask(Join).await {
                stream(socket, &mut subscription.0).await;
                let _ = actor.tell(Leave(subscription)).await;
            }
        })
}

async fn stream(mut socket: WebSocket, count: &mut watch::Receiver<usize>) {
    let heartbeat = Duration::from_secs(25);
    let mut ticks = time::interval_at(time::Instant::now() + heartbeat, heartbeat);
    ticks.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
    let mut awaiting_pong = false;
    loop {
        let outgoing = tokio::select! {
            changed = count.changed() => {
                if changed.is_err() { break; }
                let snapshot = *count.borrow_and_update();
                Frame::Text(serde_json::json!({ "connections": snapshot }).to_string().into())
            }
            frame = socket.recv() => match frame {
                Some(Ok(Frame::Pong(_))) => { awaiting_pong = false; continue; }
                Some(Ok(Frame::Ping(_))) => continue,
                _ => break,
            },
            _ = ticks.tick() => {
                if awaiting_pong { break; }
                awaiting_pong = true;
                Frame::Ping(Default::default())
            }
        };
        if !matches!(
            time::timeout(heartbeat, socket.send(outgoing)).await,
            Ok(Ok(()))
        ) {
            break;
        }
    }
}
