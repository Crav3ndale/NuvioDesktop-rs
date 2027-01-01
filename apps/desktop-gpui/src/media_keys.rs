//! The media keys and the player controls of a Linux desktop (MPRIS), as in `LinuxMprisPlayer.kt`. The app is
//! on the session bus only while it has a video open.
use crate::{Player, player::Command};
use gpui::{AppContext, Context};
use std::collections::HashMap;
use tokio::sync::{mpsc, watch};
use zbus::{
    connection::{Builder, Connection},
    zvariant::{ObjectPath, Value},
};

const PATH: &str = "/org/mpris/MediaPlayer2";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Key {
    Play,
    Pause,
    PlayPause,
}

#[derive(Clone, Default, PartialEq)]
struct Playing {
    playing: bool,
    title: String,
    episode: String,
    poster: String,
}

/// Dropping it takes the app off the bus.
pub(crate) struct MediaKeys {
    state: watch::Sender<Playing>,
    _keys: gpui::Task<()>,
}

impl MediaKeys {
    fn change(&self, change: impl FnOnce(&mut Playing)) {
        self.state.send_if_modified(|state| {
            let old = state.clone();
            change(state);
            *state != old
        });
    }
}

impl Player {
    pub(crate) fn start_media_keys(&mut self, cx: &mut Context<Self>) {
        let first = Playing {
            title: self.title.clone(),
            ..Default::default()
        };
        let (state, states) = watch::channel(first);
        let (pressed, mut presses) = mpsc::unbounded_channel();
        if !cfg!(test) {
            cx.background_spawn(async move {
                if let Err(error) = on_session_bus(states, pressed).await {
                    log::warn!("no media keys: {error}");
                }
            })
            .detach();
        }
        let keys = cx.spawn(async move |this, cx| {
            while let Some(key) = presses.recv().await {
                if this.update(cx, |view, cx| view.media_key(key, cx)).is_err() {
                    break;
                }
            }
        });
        self.media_keys = Some(MediaKeys { state, _keys: keys });
    }

    pub(crate) fn describe_media(&self, episode: Option<String>, poster: Option<String>) {
        if let Some(keys) = &self.media_keys {
            keys.change(|state| {
                state.episode = episode.unwrap_or_default();
                state.poster = poster.unwrap_or_default();
            });
        }
    }

    pub(crate) fn tell_media_keys(&self) {
        let playback = &self.output.playback;
        let playing = !playback.paused && !playback.ended && self.output.error.is_none();
        if let Some(keys) = &self.media_keys {
            keys.change(|state| state.playing = playing);
        }
    }

    fn media_key(&mut self, key: Key, cx: &mut Context<Self>) {
        if let Some(command) = command(key, self.output.playback.ended) {
            self.send(command);
            cx.notify();
        }
    }
}

fn command(key: Key, ended: bool) -> Option<Command> {
    match key {
        Key::PlayPause => Some(Command::Toggle),
        // From the start again.
        Key::Play if ended => Some(Command::Toggle),
        Key::Play => Some(Command::SetPaused(false)),
        Key::Pause => (!ended).then_some(Command::SetPaused(true)),
    }
}

async fn on_session_bus(
    states: watch::Receiver<Playing>,
    pressed: mpsc::UnboundedSender<Key>,
) -> zbus::Result<()> {
    let connection = export(Builder::session()?, &states, pressed)?.build().await?;
    let name = format!("org.mpris.MediaPlayer2.nuvio_rs.instance{}", std::process::id());
    connection.request_name(name).await?;
    follow(connection, states).await
}

fn export<'a>(
    bus: Builder<'a>,
    states: &watch::Receiver<Playing>,
    pressed: mpsc::UnboundedSender<Key>,
) -> zbus::Result<Builder<'a>> {
    let state = states.borrow().clone();
    bus.serve_at(PATH, Root)?
        .serve_at(PATH, Transport { state, pressed })
}

/// Until the video closes.
async fn follow(connection: Connection, mut states: watch::Receiver<Playing>) -> zbus::Result<()> {
    let transport = connection.object_server().interface::<_, Transport>(PATH).await?;
    // What changed while the bus answered.
    states.mark_changed();
    while states.changed().await.is_ok() {
        let next = states.borrow_and_update().clone();
        let mut served = transport.get_mut().await;
        let old = std::mem::replace(&mut served.state, next);
        let emitter = transport.signal_emitter();
        if old.playing != served.state.playing {
            served.playback_status_changed(emitter).await?;
        }
        let described = |state: &Playing| (state.title.clone(), state.episode.clone(), state.poster.clone());
        if described(&old) != described(&served.state) {
            served.metadata_changed(emitter).await?;
        }
    }
    connection.close().await
}

struct Root;

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    fn raise(&self) {}
    fn quit(&self) {}
    #[zbus(property)]
    fn can_quit(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_raise(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn identity(&self) -> &str {
        "Nuvio-rs"
    }
    /// Where the desktop takes the icon from.
    #[zbus(property)]
    fn desktop_entry(&self) -> &str {
        crate::APP_ID
    }
    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }
    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct Transport {
    state: Playing,
    pressed: mpsc::UnboundedSender<Key>,
}

impl Transport {
    fn press(&self, key: Key) {
        let _ = self.pressed.send(key);
    }
}

/// The official app does not offer to seek or to change the episode either.
#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Transport {
    fn play(&self) {
        self.press(Key::Play);
    }
    fn pause(&self) {
        self.press(Key::Pause);
    }
    fn play_pause(&self) {
        self.press(Key::PlayPause);
    }
    fn stop(&self) {
        self.press(Key::Pause);
    }
    fn next(&self) {}
    fn previous(&self) {}
    fn seek(&self, _offset: i64) {}
    fn set_position(&self, _track_id: ObjectPath<'_>, _position: i64) {}
    fn open_uri(&self, _uri: &str) {}
    #[zbus(property)]
    fn playback_status(&self) -> &str {
        if self.state.playing { "Playing" } else { "Paused" }
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<&'static str, Value<'static>> {
        let track = ObjectPath::from_static_str_unchecked("/com/nuvio/app/CurrentTrack");
        let texts = [
            ("xesam:title", &self.state.title),
            ("xesam:album", &self.state.episode),
            ("mpris:artUrl", &self.state.poster),
        ];
        let texts = texts.into_iter().filter(|(_, text)| !text.trim().is_empty());
        let texts = texts.map(|(key, text)| (key, Value::from(text.clone())));
        std::iter::once(("mpris:trackid", Value::from(track)))
            .chain(texts)
            .collect()
    }
    #[zbus(property)]
    fn rate(&self) -> f64 {
        1.
    }
    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        1.
    }
    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        1.
    }
    #[zbus(property)]
    fn volume(&self) -> f64 {
        1.
    }
    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        0
    }
    #[zbus(property)]
    fn can_play(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_pause(&self) -> bool {
        true
    }
    #[zbus(property(emits_changed_signal = "const"))]
    fn can_control(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn can_seek(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;
    use std::time::Duration;

    #[test]
    fn keys_ask_for_a_state_and_play_starts_an_ended_video_again() {
        assert!(matches!(
            command(Key::Play, false),
            Some(Command::SetPaused(false))
        ));
        assert!(matches!(
            command(Key::Pause, false),
            Some(Command::SetPaused(true))
        ));
        assert!(matches!(command(Key::PlayPause, false), Some(Command::Toggle)));
        assert!(matches!(command(Key::Play, true), Some(Command::Toggle)));
        assert!(command(Key::Pause, true).is_none());
    }

    /// Two ends of a socket, so that no desktop sees the test.
    #[tokio::test]
    async fn the_desktop_reads_what_plays_and_its_keys_arrive() {
        let work = async {
            let (app, desktop) = std::os::unix::net::UnixStream::pair().unwrap();
            let first = Playing {
                title: "A film".into(),
                ..Default::default()
            };
            let (state, states) = watch::channel(first);
            let (pressed, mut presses) = mpsc::unbounded_channel();
            let app = Builder::async_io_unix_stream(app)
                .server(zbus::Guid::generate())
                .unwrap()
                .p2p();
            let app = export(app, &states, pressed).unwrap().build();
            let (app, desktop) = tokio::join!(app, Builder::async_io_unix_stream(desktop).p2p().build());
            let (app, desktop) = (app.unwrap(), desktop.unwrap());
            let served = tokio::spawn(follow(app, states));

            let root = zbus::Proxy::new(&desktop, "a.b", PATH, "org.mpris.MediaPlayer2");
            let entry: String = root.await.unwrap().get_property("DesktopEntry").await.unwrap();
            assert_eq!(entry, crate::APP_ID);

            let player = zbus::Proxy::new(&desktop, "a.b", PATH, "org.mpris.MediaPlayer2.Player");
            let player = player.await.unwrap();
            let status: String = player.get_property("PlaybackStatus").await.unwrap();
            assert_eq!(status, "Paused");
            for (method, key) in [
                ("PlayPause", Key::PlayPause),
                ("Play", Key::Play),
                ("Pause", Key::Pause),
                ("Stop", Key::Pause),
            ] {
                player.call_method(method, &()).await.unwrap();
                assert_eq!(presses.recv().await, Some(key));
            }

            let mut changes = player.receive_property_changed::<String>("PlaybackStatus").await;
            // The first is the state there was.
            changes.next().await;
            state.send_modify(|state| {
                state.playing = true;
                state.episode = "S1E2".into();
            });
            assert_eq!(changes.next().await.unwrap().get().await.unwrap(), "Playing");
            let bus = zbus::Proxy::new(&desktop, "a.b", PATH, "org.freedesktop.DBus.Properties");
            let args = ("org.mpris.MediaPlayer2.Player", "Metadata");
            let about: zbus::zvariant::OwnedValue = bus.await.unwrap().call("Get", &args).await.unwrap();
            let about = HashMap::<String, Value>::try_from(Value::from(about)).unwrap();
            assert_eq!(about["xesam:title"], Value::from("A film"));
            assert_eq!(about["xesam:album"], Value::from("S1E2"));
            assert!(!about.contains_key("mpris:artUrl"));

            drop(state);
            served.await.unwrap().unwrap();
        };
        tokio::time::timeout(Duration::from_secs(20), work).await.unwrap();
    }
}
