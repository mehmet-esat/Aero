//! YouTube's script, against a player that behaves like YouTube's.

mod common;

use aero_core::engine::{Engine, EngineEvent};
use common::{Browser, TAB, page};
use std::time::Duration;

const SCRIPT: &str = include_str!("../../aero-adblock/src/sites/youtube.js");

/// `calls` holds what the player was told to load, `body` what was sent to the server.
const PLAYER: &str = "<div id=movie_player><video></video></div><script>
const calls = [], player = document.querySelector('#movie_player');
player.getVideoData = () => ({ video_id: 'one' });
player.loadVideoById = (id, from) => calls.push(id + '@' + from);
const request = (id, more) => ({ videoId: id, playbackContext: { contentPlaybackContext: {} }, ...more });
const params = o => { const r = JSON.parse(JSON.stringify(o)); return String((r.playerRequest ?? r).params); };
const answer = (id, status) => JSON.parse(JSON.stringify({ playabilityStatus: { status }, videoDetails: { videoId: id }, adSlots: [1], playerConfig: { audioConfig: { muteOnStart: true } } }));
const say = (...all) => document.title = 'said ' + all.join(' ');
</script>";

fn answer(path: &str) -> Option<String> {
    let first = |ads: &str| {
        format!("var ytInitialPlayerResponse = {{ videoDetails: {{ videoId: 'one' }}, playerConfig: {{ playbackStartConfig: {{ startSeconds: 42 }} }} {ads} }};")
    };
    let (before, then) = match path.split('?').next()? {
        "/ask" => (
            String::new(),
            "say(params(request('a')), params({ playerRequest: request('b') }), params(request('c', { params: 'ugUEEgJ0cg%3D%3D' })), params(request('c', { params: '8AEByAMT' })), params({ videoId: 'd' }))",
        ),
        "/refused" => (
            String::new(),
            "const p = [params(request('one'))]; answer('one', 'UNPLAYABLE'); p.push(params(request('one'))); answer('one', 'UNPLAYABLE'); setTimeout(() => say(...p, ...calls), 300)",
        ),
        "/fine" => (String::new(), "params(request('one')); const r = answer('one', 'OK'); setTimeout(() => say(calls.length, 'adSlots' in r), 300)"),
        // The second answer is to nothing that was asked without ads.
        "/sound" => (String::new(), "params(request('one')); say(...[1, 2].map(() => 'muteOnStart' in answer('one', 'OK').playerConfig.audioConfig))"),
        "/watch" if path.ends_with("ads") => (first(", adSlots: [1]"), "setTimeout(() => say(...calls), 300)"),
        "/watch" => (first(""), "setTimeout(() => say(calls.length), 300)"),
        "/embed" => (first(", adSlots: [1]"), "setTimeout(() => say(calls.length), 300)"),
        "/shorts/one" => (String::new(), "say(params(request('one')))"),
        _ => return page("<title>other</title>"),
    };
    page(&format!("<script>{SCRIPT}</script><script>{before}</script>{PLAYER}<script>{then}</script>"))
}

#[test]
fn youtube_is_asked_for_videos_without_ads() {
    let Some(b) = Browser::new(answer) else { return };
    b.open("other");
    b.engine.set_visible(TAB, true);
    b.hear(Duration::from_secs(20), |ev| matches!(ev, EngineEvent::LoadEnd { .. }).then_some(())).unwrap();
    let mut wrong = Vec::new();
    for (path, wanted) in [
        ("ask", "eAFgAQ%3D%3D eAFgAQ%3D%3D ugUEEgJ0cngBYAE%3D 8AEByAMT undefined"),
        // Asked once more, the plain way, and then left alone.
        ("refused", "eAFgAQ%3D%3D undefined one@0"),
        ("fine", "0 false"),
        ("sound", "false true"),
        // What came with the page had ads: from where it was to start.
        ("watch?ads", "one@42"),
        ("watch", "0"),
        ("embed", "0"),
        ("shorts/one", "undefined"),
    ] {
        b.engine.navigate(TAB, &b.at(path));
        let said = b.hear(Duration::from_secs(20), |ev| match ev {
            EngineEvent::TitleChanged { title, .. } => title.strip_prefix("said ").map(str::to_string),
            _ => None,
        });
        if said.as_deref() != Some(wanted) {
            wrong.push(format!("{path}: {said:?}, not {wanted:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
