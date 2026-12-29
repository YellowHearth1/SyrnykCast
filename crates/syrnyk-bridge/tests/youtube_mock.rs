//! Exercises the YouTube connector against a local imitation of the Data API and the chat stream,
//! with a door between them that can stop passing anything, as a dead connection does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;
use syrnyk_bridge::tokens::{OAuthApp, TokenCell};
use syrnyk_bridge::youtube::{YouTubeClient, YouTubeConfig};
use syrnyk_bridge::{AccountKind, BridgeEvent, OAuthTokens, now_ms};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio::time::timeout;
use tokio_stream::wrappers::ReceiverStream;
use tonic::codegen::{Body, Service, StdError, http};
use tonic::{Request, Response, Status};

#[allow(dead_code)]
#[path = "../src/youtube_proto.rs"]
mod proto;

const WAIT: Duration = Duration::from_secs(20);

/// The place each request asked to go on from.
type Asked = Arc<Mutex<Vec<Option<String>>>>;

/// `StreamList` as YouTube answers it: one message right away, then nothing, and the connection stays.
#[derive(Clone)]
struct ChatStream {
    asked: Asked,
    /// A place that is answered with an error.
    refused: Option<&'static str>,
}

fn item(number: usize) -> proto::LiveChatMessage {
    proto::LiveChatMessage {
        id: Some(format!("m{number}")),
        snippet: Some(proto::LiveChatMessageSnippet {
            r#type: Some(proto::TYPE_TEXT_MESSAGE),
            published_at: Some("2026-11-18T10:07:13Z".into()),
            text_message_details: Some(proto::LiveChatTextMessageDetails {
                message_text: Some(format!("повідомлення {number}")),
            }),
            ..Default::default()
        }),
        author_details: Some(proto::LiveChatMessageAuthorDetails {
            channel_id: Some("UC1".into()),
            display_name: Some("Олена".into()),
            ..Default::default()
        }),
    }
}

impl tonic::server::ServerStreamingService<proto::LiveChatMessageListRequest> for ChatStream {
    type Response = proto::LiveChatMessageListResponse;
    type ResponseStream = ReceiverStream<Result<Self::Response, Status>>;
    type Future = Pin<
        Box<dyn Future<Output = Result<Response<Self::ResponseStream>, Status>> + Send + 'static>,
    >;

    fn call(&mut self, request: Request<proto::LiveChatMessageListRequest>) -> Self::Future {
        let this = self.clone();
        Box::pin(async move {
            let place = request.into_inner().page_token;
            let number = {
                let mut asked = this.asked.lock().unwrap();
                asked.push(place.clone());
                asked.len()
            };
            if place.is_some() && place.as_deref() == this.refused {
                return Err(Status::invalid_argument("pageTokenInvalid"));
            }
            let (sender, receiver) = mpsc::channel(4);
            let answer = proto::LiveChatMessageListResponse {
                offline_at: None,
                next_page_token: Some(format!("after-{number}")),
                items: vec![item(number)],
            };
            sender.send(Ok(answer)).await.unwrap();
            // The stream stays open and silent.
            tokio::spawn(async move { sender.closed().await });
            Ok(Response::new(ReceiverStream::new(receiver)))
        })
    }
}

impl tonic::server::NamedService for ChatStream {
    const NAME: &'static str = "youtube.api.v3.V3DataLiveChatMessageService";
}

impl<B> Service<http::Request<B>> for ChatStream
where
    B: Body + Send + 'static,
    B::Error: Into<StdError> + Send + 'static,
{
    type Response = http::Response<tonic::body::Body>;
    type Error = Infallible;
    type Future =
        Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send + 'static>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: http::Request<B>) -> Self::Future {
        let this = self.clone();
        Box::pin(async move {
            let codec = tonic_prost::ProstCodec::default();
            Ok(tonic::server::Grpc::new(codec)
                .server_streaming(this, request)
                .await)
        })
    }
}

/// Passes connections on to `to`. When `died` turns true, those already open go on to look open and
/// pass nothing more; new ones work.
async fn door(to: SocketAddr, died: watch::Receiver<bool>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut from, _)) = listener.accept().await {
            let mut died = died.clone();
            died.mark_unchanged();
            tokio::spawn(async move {
                let mut to = TcpStream::connect(to).await.unwrap();
                tokio::select! {
                    _ = tokio::io::copy_bidirectional(&mut from, &mut to) => {}
                    _ = died.changed() => std::future::pending::<()>().await,
                }
            });
        }
    });
    address
}

struct Mock {
    asked: Asked,
    died: watch::Sender<bool>,
    client: YouTubeClient,
}

async fn start(refused: Option<&'static str>) -> Mock {
    let api = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api_address = api.local_addr().unwrap();
    let chat = json!({"items": [{"snippet": {"liveChatId": "chat-1"}}]});
    let routes = Router::new().route("/liveBroadcasts", get(move || async move { Json(chat) }));
    tokio::spawn(async move { axum::serve(api, routes).await.unwrap() });

    let asked = Asked::default();
    let stream = ChatStream {
        asked: Arc::clone(&asked),
        refused,
    };
    let grpc = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let grpc_address = grpc.local_addr().unwrap();
    let incoming = tonic::transport::server::TcpIncoming::from(grpc);
    tokio::spawn(async move {
        tonic::transport::Server::builder()
            .add_service(stream)
            .serve_with_incoming(incoming)
            .await
            .unwrap();
    });
    let (died, watching) = watch::channel(false);
    let door = door(grpc_address, watching).await;

    let http = reqwest::Client::new();
    let app = OAuthApp {
        client_id: "app".into(),
        client_secret: "secret".into(),
        token_url: format!("http://{api_address}/token"),
    };
    let tokens = OAuthTokens {
        access_token: "valid".into(),
        refresh_token: Some("refresh".into()),
        expires_at_ms: now_ms() + 3_600_000,
        scopes: Vec::new(),
    };
    let (events, _) = mpsc::channel(16);
    let token = TokenCell::new(AccountKind::YouTubeBot, app, http.clone(), tokens, events);
    let config = YouTubeConfig {
        data_api_url: format!("http://{api_address}"),
        grpc_url: format!("http://{door}"),
        ask_after: Duration::from_millis(300),
        answer_within: Duration::from_millis(300),
        retry_after: Duration::from_millis(100),
    };
    Mock {
        asked,
        died,
        client: YouTubeClient::new(config, http, token),
    }
}

/// The text of the next message, past reports of the connection.
async fn next_message(events: &mut mpsc::Receiver<BridgeEvent>) -> String {
    timeout(WAIT, async {
        loop {
            if let BridgeEvent::Chat { message, .. } = events.recv().await.unwrap() {
                return message.text;
            }
        }
    })
    .await
    .expect("no message came")
}

#[tokio::test]
async fn a_chat_whose_connection_died_without_a_word_goes_on_where_it_stopped() {
    let mock = start(None).await;
    let (events, mut received) = mpsc::channel(16);
    tokio::spawn(mock.client.clone().run(events));
    assert_eq!(next_message(&mut received).await, "повідомлення 1");
    // A quiet chat is not taken for a dead one.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(mock.asked.lock().unwrap().len(), 1);

    mock.died.send(true).unwrap();
    assert_eq!(next_message(&mut received).await, "повідомлення 2");
    assert_eq!(*mock.asked.lock().unwrap(), [None, Some("after-1".into())]);
}

#[tokio::test]
async fn a_place_that_youtube_does_not_take_is_not_asked_for_again() {
    let mock = start(Some("after-1")).await;
    let (events, mut received) = mpsc::channel(16);
    tokio::spawn(mock.client.clone().run(events));
    assert_eq!(next_message(&mut received).await, "повідомлення 1");
    mock.died.send(true).unwrap();
    assert_eq!(next_message(&mut received).await, "повідомлення 3");
    assert_eq!(
        *mock.asked.lock().unwrap(),
        [None, Some("after-1".into()), None]
    );
}
