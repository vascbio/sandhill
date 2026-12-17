//! A conversation's command line, also used for the agent's sign-in.

use std::{cell::Cell, rc::Rc};

use nsh_base::TerminalEmulatorEvent;
use nsh_core::prelude::*;
use sandhill_proto::{Call, TerminalEvent, TerminalInfo};
use sandhill_terminal::{
    GhosttyTerminal, GhosttyTerminalApi, GhosttyTerminalEvent, TerminalBuffer, ghostty_terminal,
};
use serde_json::Value;

use crate::{daemon::Daemon, look};

#[derive(Clone)]
pub(crate) struct AgentTerminal {
    daemon: Rc<Daemon>,
    id: String,
    buffer: TerminalBuffer,
    reference: ComponentRef<GhosttyTerminal>,
    offset: Rc<Cell<Option<u64>>>,
    claude: bool,
}

impl PartialEq for AgentTerminal {
    fn eq(&self, other: &Self) -> bool {
        self.buffer == other.buffer
    }
}

impl AgentTerminal {
    /// `cols` × `rows`: the size its program was started with. Until a
    /// view of it is shown, Sandhill reads its screen at that size (an
    /// 80 × 24 buffer read Claude Code's 100 × 30 screen jumbled).
    pub fn new(
        info: &TerminalInfo,
        daemon: Rc<Daemon>,
        (cols, rows): (u16, u16),
    ) -> anyhow::Result<Self> {
        Ok(Self {
            daemon,
            id: info.id.clone(),
            buffer: TerminalBuffer::with_cells(10_000, cols, rows)?,
            reference: component_ref(),
            offset: Rc::default(),
            claude: info.kind == "claude",
        })
    }

    pub fn offset(&self) -> Option<u64> {
        self.offset.get()
    }

    pub fn feed(&self, event: &TerminalEvent) {
        let Some(mut bytes) = event
            .data
            .as_deref()
            .and_then(|data| sandhill_proto::decode_base64(data).ok())
        else {
            return;
        };
        if let Some(start) = event.offset {
            let end = start.saturating_add(bytes.len() as u64);
            let next = self.offset.get().unwrap_or(start);
            if end <= next {
                return;
            }
            bytes.drain(..next.saturating_sub(start) as usize);
            self.offset.set(Some(end));
        }
        if let Some(api) = self.reference.api::<GhosttyTerminalApi>() {
            if event.replay {
                api.replay(&bytes);
            } else {
                api.write(&bytes);
            }
        } else {
            for event_out in self.buffer.feed(&bytes) {
                if let TerminalEmulatorEvent::Reply(bytes) = event_out
                    && !event.replay
                {
                    self.input(&bytes);
                }
            }
        }
    }

    pub fn trust_answer(&self) -> Option<bool> {
        self.claude
            .then(|| super::composer::trust_question(&self.buffer.screen_text()))
            .flatten()
    }

    pub fn asks_trust(&self) -> bool {
        self.trust_answer().is_some()
    }

    /// The agent's screen as text, as Sandhill reads it.
    pub fn screen_text(&self) -> String {
        self.buffer.screen_text()
    }

    pub fn mode(&self) -> Option<&'static str> {
        super::composer::screen_mode(&self.buffer.screen_text())
    }

    pub async fn send_key(&self, key: &str) -> anyhow::Result<()> {
        let _: Value = self
            .daemon
            .call_in_order(Call::TerminalInput {
                terminal: self.id.clone(),
                data: key.to_owned(),
            })
            .await?;
        Ok(())
    }

    pub async fn command(&self, command: &str) -> anyhow::Result<()> {
        self.send_key(command).await?;
        timer(std::time::Duration::from_millis(60)).await;
        self.send_key("\r").await
    }

    fn input(&self, bytes: &[u8]) {
        let _done = self.daemon.call_in_order::<Value>(Call::TerminalInput {
            terminal: self.id.clone(),
            data: String::from_utf8_lossy(bytes).into_owned(),
        });
    }

    pub fn view(&self, test_id: &str) -> View {
        let input = self.clone();
        let resize = self.clone();
        provide_context(self.buffer.clone());
        view().size_full().p(px(look::GAP_6)).child(
            ghostty_terminal()
                .component_ref(&self.reference)
                .test_id(test_id)
                .native_renderer(true)
                .transparent(true)
                .font_family(look::picked_code_font)
                .ligatures(look::code_ligatures)
                .font_size(move || px(look::code()))
                .line_height(move || px(look::code_line()))
                .on_data(move |bytes: &Vec<u8>| input.input(bytes))
                .on_resize(move |event: &GhosttyTerminalEvent| {
                    if let GhosttyTerminalEvent::Resize(cols, rows) = *event {
                        let _done = resize.daemon.call_in_order::<Value>(Call::ResizeTerminal {
                            terminal: resize.id.clone(),
                            cols: cols as u16,
                            rows: rows as u16,
                        });
                    }
                })
                .on_open_link(|link: &sandhill_terminal::Link| {
                    if link.target.starts_with("https://") || link.target.starts_with("http://") {
                        drop(open_url(link.target.clone()));
                    }
                }),
        )
    }
}
