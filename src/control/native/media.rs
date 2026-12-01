use super::*;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
pub struct Player {
    manager: Manager,
    session: Option<(String, Session)>,
}
impl Player {
    pub fn new() -> std::result::Result<Self, String> {
        Ok(Self {
            manager: Manager::RequestAsync()
                .map_err(|e| e.to_string())?
                .join()
                .map_err(|e| e.to_string())?,
            session: None,
        })
    }
    pub fn read(&mut self) -> std::result::Result<Option<Media>, String> {
        let session = match self.manager.GetCurrentSession() {
            Ok(s) => s,
            Err(_) => {
                self.session = None;
                return Ok(None);
            }
        };
        let properties = session
            .TryGetMediaPropertiesAsync()
            .map_err(|e| e.to_string())?
            .join()
            .map_err(|e| e.to_string())?;
        let title = properties
            .Title()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let artist = properties
            .Artist()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let source = session
            .SourceAppUserModelId()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let info = session.GetPlaybackInfo().map_err(|e| e.to_string())?;
        let playing = info.PlaybackStatus().ok() == Some(Status::Playing);
        let controls = info.Controls().map_err(|e| e.to_string())?;
        let can_play = controls.IsPlayPauseToggleEnabled().unwrap_or(false)
            || if playing {
                controls.IsPauseEnabled().unwrap_or(false)
            } else {
                controls.IsPlayEnabled().unwrap_or(false)
            };
        let identity = session.cast::<IUnknown>().map_err(|e| e.to_string())?;
        let id = format!(
            "{:x}\0{source}\0{title}\0{artist}",
            identity.as_raw() as usize
        );
        self.session = Some((id.clone(), session));
        Ok(Some(Media {
            id,
            title,
            artist,
            source,
            playing,
            can_play,
            can_previous: controls.IsPreviousEnabled().unwrap_or(false),
            can_next: controls.IsNextEnabled().unwrap_or(false),
        }))
    }
    pub fn apply(&self, id: &str, command: MediaCommand) -> std::result::Result<(), String> {
        let (key, session) = self.session.as_ref().ok_or("No active media session.")?;
        if key != id {
            return Err("The media session changed. Try again with the current player.".into());
        }
        let request = match command {
            MediaCommand::Previous => session.TrySkipPreviousAsync(),
            MediaCommand::Next => session.TrySkipNextAsync(),
            MediaCommand::Toggle => {
                let info = session.GetPlaybackInfo().map_err(|e| e.to_string())?;
                if info
                    .Controls()
                    .is_ok_and(|c| c.IsPlayPauseToggleEnabled().unwrap_or(false))
                {
                    session.TryTogglePlayPauseAsync()
                } else if info.PlaybackStatus().ok() == Some(Status::Playing) {
                    session.TryPauseAsync()
                } else {
                    session.TryPlayAsync()
                }
            }
        }
        .map_err(|e| e.to_string())?;
        if request.join().map_err(|e| e.to_string())? {
            Ok(())
        } else {
            Err("This player did not accept the media command.".into())
        }
    }
}
