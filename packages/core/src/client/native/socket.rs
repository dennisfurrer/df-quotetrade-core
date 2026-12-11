// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The websocket for native programs: a [`Feed`] carries one [`crate::live::Session`] over
//! tokio-tungstenite and hands back [`crate::live::Event`]s, each frame's text beside it when
//! asked. What is wanted is subscribed again on every open; frames go out as the session's rate
//! allows. [`keep_listen_key_alive`] keeps an account's listen key from lapsing.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::{SinkExt, StreamExt};
use tokio::{
    net::TcpStream,
    sync::{mpsc, oneshot},
    task::JoinHandle,
    time::{Instant, sleep_until},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, Utf8Bytes},
};

use crate::account::listen_key;
use crate::client::native::{Native, clock};
use crate::client::{Client, Credentials};
use crate::live::{Event, FeedError, Refused, Session, Tick};

enum Command {
    Subscribe(String, oneshot::Sender<Result<(), Refused>>),
    Unsubscribe(String),
    ListenKey(String, Option<i64>, oneshot::Sender<Result<(), Refused>>),
    Send(String, oneshot::Sender<Result<(), Refused>>),
}

/// An event, and for a frame the text it arrived as.
type Delivered = (Event, Option<Utf8Bytes>);

/// One websocket connection, kept open. Dropping the feed closes it.
pub struct Feed {
    commands: mpsc::UnboundedSender<Command>,
    events: mpsc::UnboundedReceiver<Delivered>,
    task: JoinHandle<()>,
}

impl Feed {
    /// Connects to the session's socket on the current tokio runtime.
    #[must_use]
    pub fn start(session: Session) -> Feed {
        let url = session.url().to_owned();
        Feed::start_at(url, session)
    }

    /// Connects to `url` instead of the session's: a proxy, or a test.
    #[must_use]
    pub fn start_at(url: impl Into<String>, session: Session) -> Feed {
        let (commands, inbox) = mpsc::unbounded_channel();
        let (outbox, events) = mpsc::unbounded_channel();
        let task = tokio::spawn(run(url.into(), session, inbox, outbox));
        Feed { commands, events, task }
    }

    async fn ask(
        &self,
        command: impl FnOnce(oneshot::Sender<Result<(), Refused>>) -> Command,
    ) -> Result<(), FeedError> {
        let (reply, answer) = oneshot::channel();
        self.commands.send(command(reply)).map_err(|_| FeedError::Stopped)?;
        Ok(answer.await.map_err(|_| FeedError::Stopped)??)
    }

    /// Follows `symbol`'s quotes from now on, across reconnects (liquidity socket).
    pub async fn subscribe(&self, symbol: &str) -> Result<(), FeedError> {
        let symbol = symbol.to_owned();
        self.ask(|reply| Command::Subscribe(symbol, reply)).await
    }

    pub fn unsubscribe(&self, symbol: &str) -> Result<(), FeedError> {
        self.commands.send(Command::Unsubscribe(symbol.to_owned())).map_err(|_| FeedError::Stopped)
    }

    /// Follows the account with `listen_key` (account socket), in place of any key before it.
    pub async fn set_listen_key(&self, listen_key: &str, account: Option<i64>) -> Result<(), FeedError> {
        let key = listen_key.to_owned();
        self.ask(|reply| Command::ListenKey(key, account, reply)).await
    }

    /// Sends a method request ([`crate::live::method`]) on the open socket.
    pub async fn send(&self, frame: String) -> Result<(), FeedError> {
        self.ask(|reply| Command::Send(frame, reply)).await
    }

    /// The next event; `None` once the feed has stopped.
    pub async fn next(&mut self) -> Option<Event> {
        self.events.recv().await.map(|(event, _)| event)
    }

    /// The next event, and for a frame, read or not, the text it arrived as. `None` once the feed
    /// has stopped.
    pub async fn next_with_text(&mut self) -> Option<(Event, Option<String>)> {
        let (event, text) = self.events.recv().await?;
        Some((event, text.map(|text| text.as_str().to_owned())))
    }

    /// Closes the socket and stops.
    pub fn close(self) {
        drop(self);
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.task.abort();
    }
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

enum Outcome {
    Lost(String),
    Renew,
    Stop,
}

async fn run(
    url: String,
    mut session: Session,
    mut commands: mpsc::UnboundedReceiver<Command>,
    events: mpsc::UnboundedSender<Delivered>,
) {
    loop {
        let dial = connect_async(url.as_str());
        tokio::pin!(dial);
        let dialled = loop {
            tokio::select! {
                dialled = &mut dial => break dialled,
                command = commands.recv() => match command {
                    Some(command) => handle(&mut session, command),
                    None => return,
                },
            }
        };
        let (reason, retry) = match dialled {
            Ok((mut socket, _)) => match open(&mut socket, &mut session, &mut commands, &events).await {
                Outcome::Lost(reason) => (reason, session.closed(clock(), random())),
                Outcome::Renew => ("the socket reached its day".to_owned(), session.renewed()),
                Outcome::Stop => return,
            },
            Err(error) => (error.to_string(), session.closed(clock(), random())),
        };
        let until = Instant::now() + Duration::from_millis(retry.after_ms);
        if events.send((Event::Closed { reason, retry }, None)).is_err() {
            return;
        }
        loop {
            tokio::select! {
                () = sleep_until(until) => break,
                command = commands.recv() => match command {
                    Some(command) => handle(&mut session, command),
                    None => return,
                },
            }
        }
    }
}

async fn open(
    socket: &mut Socket,
    session: &mut Session,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    events: &mpsc::UnboundedSender<Delivered>,
) -> Outcome {
    if let Err(reason) = send(socket, session.opened(clock())).await {
        return Outcome::Lost(reason);
    }
    if events.send((Event::Opened, None)).is_err() {
        return Outcome::Stop;
    }
    loop {
        let wake = session.due().map(|at| Instant::now() + Duration::from_millis(at.saturating_sub(clock())));
        tokio::select! {
            message = socket.next() => match message {
                Some(Ok(Message::Text(text))) => {
                    let event = match session.received(clock(), &text) {
                        Ok(frame) => Event::Frame(Box::new(frame)),
                        Err(bad) => Event::Unreadable(bad),
                    };
                    if events.send((event, Some(text))).is_err() {
                        return Outcome::Stop;
                    }
                }
                Some(Ok(Message::Close(frame))) => {
                    return Outcome::Lost(frame.map_or_else(|| "the venue closed the socket".to_owned(), |frame| frame.reason.to_string()));
                }
                Some(Ok(_)) => session.heard(clock()),
                Some(Err(error)) => return Outcome::Lost(error.to_string()),
                None => return Outcome::Lost("the socket ended".to_owned()),
            },
            command = commands.recv() => match command {
                Some(command) => {
                    handle(session, command);
                    if let Err(reason) = send(socket, session.owed(clock())).await {
                        return Outcome::Lost(reason);
                    }
                }
                None => {
                    let _ = socket.close(None).await;
                    return Outcome::Stop;
                }
            },
            () = until(wake) => match session.tick(clock()) {
                Tick::Wait => {}
                Tick::Send => {
                    if let Err(reason) = send(socket, session.owed(clock())).await {
                        return Outcome::Lost(reason);
                    }
                }
                Tick::Reconnect => {
                    let _ = socket.close(None).await;
                    return Outcome::Lost("nothing arrived for too long".to_owned());
                }
                Tick::Renew => {
                    let _ = socket.close(None).await;
                    return Outcome::Renew;
                }
            },
        }
    }
}

async fn send(socket: &mut Socket, frames: Vec<String>) -> Result<(), String> {
    for frame in frames {
        socket.send(Message::text(frame)).await.map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn handle(session: &mut Session, command: Command) {
    match command {
        Command::Subscribe(symbol, reply) => {
            let _ = reply.send(session.subscribe(&symbol));
        }
        Command::Unsubscribe(symbol) => {
            session.unsubscribe(&symbol);
        }
        Command::ListenKey(key, account, reply) => {
            let _ = reply.send(session.set_listen_key(&key, account));
        }
        Command::Send(frame, reply) => {
            let _ = reply.send(session.send(frame));
        }
    }
}

async fn until(wake: Option<Instant>) {
    match wake {
        Some(at) => sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// Enough to spread reconnects; not for anything secret.
fn random() -> u64 {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| u64::from(since.subsec_nanos()));
    nanos.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ clock().rotate_left(29)
}

/// Keeps `listen_key` alive (`PUT /api/v2/userDataStream`) every `every`, while anything else
/// holds the client, and ends by itself once the last holder lets go. A keepalive that fails is
/// tried again at the next turn; [`crate::account::KEEP_ALIVE_MS`] leaves room for one.
pub fn keep_listen_key_alive<K: Credentials + Send + Sync + 'static>(
    client: &Arc<Client<Native, K>>,
    listen_key: String,
    every: Duration,
) -> JoinHandle<()> {
    let held = Arc::downgrade(client);
    tokio::spawn(async move {
        let mut ticks = tokio::time::interval_at(tokio::time::Instant::now() + every, every);
        loop {
            ticks.tick().await;
            let Some(client) = held.upgrade() else {
                return;
            };
            let _ = listen_key::keep_alive(&*client, &listen_key).await;
        }
    })
}
