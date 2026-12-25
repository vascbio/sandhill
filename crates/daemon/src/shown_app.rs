//! Stop for an app that R serves in the Viewer (Shiny). R drops an interrupt
//! that comes while the app prepares a page: httpuv, which calls Shiny for
//! it, catches it there and goes on serving. So after an interrupt the app
//! is asked for a page it doesn't have. Only an app that goes on serving
//! answers, and it is interrupted again. One that has stopped doesn't, nor
//! while R puts things away after it (`onStop`), which is left in peace.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// How long an interrupted app has to stop before it is asked.
const TO_STOP: Duration = Duration::from_millis(300);
/// How long it has to answer: it may be at another page.
const TO_ANSWER: Duration = Duration::from_secs(10);
/// From its answer to the next interrupt, when it waits for a request.
const AFTER_ANSWER: Duration = Duration::from_millis(30);

/// An app that a run goes on serving.
#[derive(Debug)]
pub struct App {
    /// `127.0.0.1:7123`.
    host: String,
    /// One interrupt of the user's is followed at a time.
    followed: AtomicBool,
}

impl App {
    pub fn at(url: &str) -> Option<Self> {
        let host = url.strip_prefix("http://")?.split('/').next()?;
        Some(Self {
            host: host.to_owned(),
            followed: AtomicBool::new(false),
        })
    }

    /// After an interrupt of the app: calls `again`, which interrupts it
    /// once more, each time the app is found to go on serving, until it
    /// says that the app's run is over.
    pub async fn follow<F: Future<Output = bool>>(&self, again: impl Fn() -> F) {
        if self.followed.swap(true, Ordering::AcqRel) {
            return;
        }
        loop {
            tokio::time::sleep(TO_STOP).await;
            if !self.answers().await {
                break;
            }
            tokio::time::sleep(AFTER_ANSWER).await;
            if !again().await {
                break;
            }
        }
        self.followed.store(false, Ordering::Release);
    }

    async fn answers(&self) -> bool {
        let asked = async {
            let mut app = TcpStream::connect(&self.host).await?;
            let request = format!(
                "GET /sandhill-still-serving HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
                self.host
            );
            app.write_all(request.as_bytes()).await?;
            app.read(&mut [0; 16]).await
        };
        matches!(tokio::time::timeout(TO_ANSWER, asked).await, Ok(Ok(n)) if n > 0)
    }
}
