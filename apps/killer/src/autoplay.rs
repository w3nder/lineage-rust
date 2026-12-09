//! `KILLER_AUTOPLAY=<character>` runs the client unattended for test sessions. It logs in with `KILLER_ACCOUNT` and
//! `KILLER_PASSWORD`, accepts the login notice, takes the first server and enters the world with that character.
//! With `--screenshot`, the capture is taken `KILLER_SCREENSHOT_FRAME` frames after the world settles. Combined with
//! `timeout`, a run leaves the client's warnings (see `killer_assets::log_once`) for that place in the log.

use crate::lobby::{Lobby, LobbyCommand, LobbyScreen};

#[derive(Debug, Default)]
pub struct Autoplay {
    character: String,
    connected: bool,
    noticed: bool,
    server: bool,
    selected: bool,
}

impl Autoplay {
    pub fn from_env() -> Option<Self> {
        let character = std::env::var("KILLER_AUTOPLAY").ok().filter(|name| !name.is_empty())?;
        log::warn!("autoplay: entrando no mundo com {character} sem interação (KILLER_AUTOPLAY)");
        Some(Self { character, ..Self::default() })
    }

    /// The next step, once each: what a player would click on the current lobby screen.
    pub fn next(&mut self, lobby: &Lobby) -> Option<LobbyCommand> {
        if lobby.pending_notice.is_some() && !self.noticed {
            self.noticed = true;
            return Some(LobbyCommand::NoticeAnswer(true));
        }
        match lobby.screen {
            LobbyScreen::Login if !self.connected && lobby.settled() && !lobby.login.account.is_empty() && !lobby.login.password.is_empty() => {
                let config = lobby.login.config()?;
                self.connected = true;
                Some(LobbyCommand::Connect { config, account: lobby.login.account.clone(), password: lobby.login.password.clone() })
            }
            LobbyScreen::Servers if !self.server => {
                let server = lobby.servers.first()?;
                self.server = true;
                Some(LobbyCommand::ChooseServer(server.id))
            }
            LobbyScreen::Characters if !self.selected && !lobby.busy => {
                let Some(slot) = lobby.characters.iter().position(|c| c.name.eq_ignore_ascii_case(&self.character)) else {
                    if !lobby.characters.is_empty() {
                        log::error!("autoplay: personagem {} não está na conta", self.character);
                        self.selected = true;
                    }
                    return None;
                };
                self.selected = true;
                Some(LobbyCommand::Select(slot))
            }
            _ => None,
        }
    }
}
