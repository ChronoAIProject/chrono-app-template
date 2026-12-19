use super::{App, Response, State};
use crate::runtime_policy::{socket_step, SocketEvent, SocketStep};
use axum::extract::ws::{close_code, CloseFrame, Message as Frame, WebSocket, WebSocketUpgrade};
use futures_util::SinkExt;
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

const RESTART_HANDSHAKE: Duration = Duration::from_secs(2);

// verus-boundary 123ec05a965ba5fe3409c271391d1f29b88150f8ccd8025b3e1dd1f56c8566b3 Waits for registered WebSocket handlers up to the original Tokio shutdown deadline.
pub(super) async fn drain(shutdown: &watch::Sender<bool>, deadline: time::Instant) {
    if time::timeout_at(deadline, shutdown.closed()).await.is_err() {
        summer::tracing::warn!(
            event = "presence_drain_timeout",
            remaining = shutdown.receiver_count(),
        );
    }
}

/// Send 1012 and read until the peer closes. The caller bounds both operations together.
// verus-boundary 4d7ad6317682427a71f0da69a56739a16578697f347ad483eb821179342ce491 Sends Axum's WebSocket restart close frame and consumes the peer's closing handshake.
async fn restart(socket: &mut WebSocket) -> Result<(), axum::Error> {
    let close = CloseFrame {
        code: close_code::RESTART,
        reason: "service restart".into(),
    };
    socket.send(Frame::Close(Some(close))).await?;
    while let Some(frame) = socket.recv().await {
        if matches!(frame?, Frame::Close(_)) {
            break;
        }
    }
    Ok(())
}

// verus-boundary 0b19a67bba1e94bed257a9dd825b08fd66a54cefde16bf253c782acbf507f54b Registers the Axum upgrade for shutdown and waits for Presence to release the subscription after streaming or restart.
pub(super) async fn upgrade(State(app): State<App>, upgrade: WebSocketUpgrade) -> Response {
    let actor = app.presence.clone();
    // Register before Axum detaches the upgraded connection from HTTP shutdown.
    let mut stopping = app.stream_shutdown.subscribe();
    upgrade
        .max_message_size(1024)
        .max_frame_size(1024)
        .on_upgrade(move |mut socket| async move {
            let mut subscription = None;
            tokio::select! {
                biased;
                _ = async { let _ = stopping.wait_for(|stop| *stop).await; } => {
                    let _ = time::timeout(RESTART_HANDSHAKE, restart(&mut socket)).await;
                }
                _ = async {
                    if let Ok(joined) = actor.ask(Join).await {
                        let count = &mut subscription.insert(joined).0;
                        stream(&mut socket, count).await;
                    }
                } => {}
            }
            if let Some(subscription) = subscription {
                let _ = actor.ask(Leave(subscription)).await;
            }
        })
}

// verus-boundary 3da078b11c41b7873f35834919e05f43217ccf60a3fc732259701f96faa37f43 Drives socket_step with Axum frames and timers, sends snapshots and heartbeats, and flushes peer close replies with a Tokio timeout.
async fn stream(socket: &mut WebSocket, count: &mut watch::Receiver<usize>) {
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
                Some(Ok(Frame::Close(_))) => {
                    // Tungstenite queued the close reply while reading the frame.
                    let _ = time::timeout(heartbeat, socket.flush()).await;
                    break;
                }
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

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::StreamExt;
    use serde_json::{json, Value};
    use std::sync::Arc;
    use tokio::{net::TcpListener, sync::Notify, task::JoinHandle};
    use tokio_tungstenite::{
        connect_async,
        tungstenite::{protocol::frame::coding::CloseCode, Message},
        MaybeTlsStream, WebSocketStream,
    };

    type Client = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

    async fn instance(upgrade_delay: Option<Duration>) -> (String, Arc<Notify>, JoinHandle<()>) {
        let config = json!({
            "name": "Studio", "permissionNamespace": "fixture", "layout": "focus", "theme": "nyx"
        });
        let app = crate::Application::new(config, &crate::Settings::new())
            .await
            .unwrap();
        let mut routes = crate::router(app.clone()).await.unwrap().route(
            "/slow",
            axum::routing::get(|| async {
                axum::body::Body::from_stream(futures_util::stream::pending::<
                    std::io::Result<String>,
                >())
            }),
        );
        let stop = Arc::new(Notify::new());
        if let Some(delay) = upgrade_delay {
            // The HTTP request has been accepted, but upgrade has not registered yet.
            let signal = stop.clone();
            routes = routes.layer(axum::middleware::from_fn(
                move |request: crate::Request, next: crate::Next| {
                    signal.notify_one();
                    async move {
                        time::sleep(delay).await;
                        next.run(request).await
                    }
                },
            ));
        }
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!(
            "ws://{}/api/v1/live/connections",
            listener.local_addr().unwrap()
        );
        let stopped = stop.clone();
        let server = tokio::spawn(async move {
            crate::serve(
                listener,
                routes,
                &app,
                async move { stopped.notified().await },
            )
            .await
            .unwrap();
            app.presence.stop_gracefully().await.unwrap();
            app.presence.wait_for_shutdown().await;
            if upgrade_delay.is_none() {
                assert_eq!(app.stream_shutdown.receiver_count(), 0);
            }
        });
        (url, stop, server)
    }

    async fn snapshot(client: &mut Client, expected: usize) {
        let frame = client.next().await.unwrap().unwrap();
        let value: Value = serde_json::from_str(frame.to_text().unwrap()).unwrap();
        assert_eq!(value, json!({"connections": expected}));
    }

    async fn expect_restart(client: &mut Client) {
        assert!(matches!(
            client.next().await,
            Some(Ok(Message::Close(Some(frame)))) if frame.code == CloseCode::Restart
        ));
    }

    #[tokio::test]
    async fn restart_waits_for_the_client_reply_and_reconnect_uses_the_new_snapshot() {
        let (url, stop, server) = instance(None).await;
        time::timeout(Duration::from_secs(4), async {
            let (mut client, _) = connect_async(&url).await.unwrap();
            snapshot(&mut client, 1).await;
            stop.notify_one();
            expect_restart(&mut client).await;
            assert!(!server.is_finished());
            client.flush().await.unwrap();
            time::timeout(Duration::from_secs(1), server)
                .await
                .unwrap()
                .unwrap();

            let (url, stop, server) = instance(None).await;
            let (mut resident, _) = connect_async(&url).await.unwrap();
            snapshot(&mut resident, 1).await;
            let (mut reconnected, _) = connect_async(&url).await.unwrap();
            snapshot(&mut reconnected, 2).await;
            snapshot(&mut resident, 2).await;
            reconnected.close(None).await.unwrap();
            assert_eq!(
                reconnected.next().await.unwrap().unwrap(),
                Message::Close(None)
            );
            snapshot(&mut resident, 1).await;
            stop.notify_one();
            expect_restart(&mut resident).await;
            resident.flush().await.unwrap();
            server.await.unwrap();
        })
        .await
        .expect("restart or reconnect stalled");
    }

    #[tokio::test]
    async fn unfinished_http_does_not_delay_restart() {
        time::timeout(Duration::from_secs(3), async {
            let (url, stop, server) = instance(None).await;
            let (mut client, _) = connect_async(&url).await.unwrap();
            snapshot(&mut client, 1).await;
            let slow = url
                .replace("ws://", "http://")
                .replace("/api/v1/live/connections", "/slow");
            let response = reqwest::get(slow).await.unwrap();
            assert_eq!(response.status(), 200);
            stop.notify_one();
            expect_restart(&mut client).await;
            client.flush().await.unwrap();
            drop(response);
            server.await.unwrap();
        })
        .await
        .expect("HTTP drain blocked the WebSocket close");
    }

    #[tokio::test]
    async fn silent_client_releases_its_subscription_at_the_handshake_deadline() {
        let (url, stop, server) = instance(None).await;
        time::timeout(Duration::from_secs(4), async {
            let (mut client, _) = connect_async(&url).await.unwrap();
            snapshot(&mut client, 1).await;
            let started = time::Instant::now();
            stop.notify_one();
            expect_restart(&mut client).await;
            // Reading the close queues a reply. Leave it unflushed until the server exits.
            server.await.unwrap();
            assert!(started.elapsed() >= Duration::from_secs(2));
            drop(client);
        })
        .await
        .expect("silent client blocked shutdown");
    }

    #[tokio::test]
    async fn accepted_upgrade_registering_after_shutdown_waits_for_the_reply() {
        let (url, _, mut server) = instance(Some(Duration::from_millis(100))).await;
        time::timeout(Duration::from_secs(2), async {
            let (mut client, _) = connect_async(&url).await.unwrap();
            expect_restart(&mut client).await;
            assert!(
                time::timeout(Duration::from_millis(100), &mut server)
                    .await
                    .is_err(),
                "serve exited before the late upgrade acknowledged 1012"
            );
            client.flush().await.unwrap();
            server.await.unwrap();
        })
        .await
        .expect("late upgrade was not released after acknowledgement");
    }

    #[tokio::test]
    async fn late_upgrade_only_gets_the_remaining_shutdown_budget() {
        let (url, _, server) = instance(Some(Duration::from_secs(2))).await;
        let started = time::Instant::now();
        time::timeout(Duration::from_millis(3750), async {
            let (mut client, _) = connect_async(&url).await.unwrap();
            expect_restart(&mut client).await;
            // Keep the acknowledgement queued until serve reaches the original deadline.
            server.await.unwrap();
            assert!(started.elapsed() >= Duration::from_secs(3));
            client.flush().await.unwrap();
            assert!(client.next().await.is_none());
        })
        .await
        .expect("HTTP completion restarted the WebSocket drain budget");
    }

    #[tokio::test]
    async fn stalled_upgrade_receives_the_restart_even_after_drain_times_out() {
        let (url, _, server) = instance(Some(Duration::from_secs(3))).await;
        time::timeout(Duration::from_secs(5), async {
            let started = time::Instant::now();
            let (mut client, _) = connect_async(&url).await.unwrap();
            assert!(started.elapsed() >= Duration::from_secs(3));
            expect_restart(&mut client).await;
            client.flush().await.unwrap();
            assert!(client.next().await.is_none());
            server.await.unwrap();
        })
        .await
        .expect("pending upgrade blocked shutdown");
    }
}
