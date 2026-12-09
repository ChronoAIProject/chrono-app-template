use super::{App, Response, State};
use crate::runtime_policy::{socket_step, SocketEvent, SocketStep};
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
    // verus-boundary fe092e8efac1e177b2adad11447c6f2110628945330d59d204299ff45fde4c31 Creates the watch channel with zero clients and spawns the Kameo actor.
    pub(super) fn start() -> ActorRef<Self> {
        Self::spawn(Self {
            connections: watch::Sender::new(0),
        })
    }

    // verus-boundary 4d1a55771e5ed9de23de3374df77c939a1d0c32e840d4201cf30f35dff497a4a Reads Tokio watch receiver_count and sends that observed value through send_replace.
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
    // verus-boundary 978a42bf730557e9d4c0286250b7e68925b35436c38f07b7a3142ce371f30f12 Subscribes the client to Tokio watch and publishes the channel's observed receiver count.
    async fn handle(&mut self, _: Join, _: &mut Context<Self, Self::Reply>) -> Self::Reply {
        let subscription = Subscription(self.connections.subscribe());
        self.publish();
        subscription
    }
}

impl Message<Leave> for Presence {
    type Reply = ();
    // verus-boundary 1767542a3c33e3b48973f78a28114302fa1a7f0926e2d5a50c64170a50303139 Drops the disconnected client's watch subscription before publishing the channel's actual receiver count.
    async fn handle(&mut self, leave: Leave, _: &mut Context<Self, Self::Reply>) {
        drop(leave.0);
        self.publish();
    }
}

// verus-boundary 3850e9d88a7177a7bbcb3b7576a8c2ea0f4a447d4d164e32d2f01de39d3d1f8d Configures Axum WebSocket limits, acquires an actor subscription and releases it when the upgraded connection ends.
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

// verus-boundary 23a51ef4812dc7bf70803f4ee9457b7b8527a44582e9ec17792355ff7760e1a6 Maps WebSocket frames and timer events into socket_step, sends its selected ping or the serialized watch count and enforces the Tokio send timeout.
async fn stream(mut socket: WebSocket, count: &mut watch::Receiver<usize>) {
    let heartbeat = Duration::from_secs(25);
    let mut ticks = time::interval_at(time::Instant::now() + heartbeat, heartbeat);
    ticks.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
    enum Input {
        Count(usize),
        Socket(SocketEvent),
    }
    let mut awaiting_pong = false;
    loop {
        let input = tokio::select! {
            changed = count.changed() => {
                if changed.is_err() { break; }
                Input::Count(*count.borrow_and_update())
            }
            frame = socket.recv() => Input::Socket(match frame {
                Some(Ok(Frame::Pong(_))) => SocketEvent::Pong,
                Some(Ok(Frame::Ping(_))) => SocketEvent::Ping,
                _ => SocketEvent::Other,
            }),
            _ = ticks.tick() => Input::Socket(SocketEvent::Tick),
        };
        let outgoing = match input {
            Input::Count(n) => {
                Frame::Text(serde_json::json!({ "connections": n }).to_string().into())
            }
            Input::Socket(event) => match socket_step(awaiting_pong, event) {
                SocketStep::Wait(pending) => {
                    awaiting_pong = pending;
                    continue;
                }
                SocketStep::Close => break,
                SocketStep::SendPing => {
                    awaiting_pong = true;
                    Frame::Ping(Default::default())
                }
            },
        };
        if !matches!(
            time::timeout(heartbeat, socket.send(outgoing)).await,
            Ok(Ok(()))
        ) {
            break;
        }
    }
}
