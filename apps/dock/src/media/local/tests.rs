use std::{env, fs};

use super::{
    persist::PersistedRepeat,
    tags::{parse_id3v2_text, split_filename},
    *,
};

#[test]
fn file_uri_encodes_spaces_accents_and_reserved_characters() {
    let path = Path::new(r"C:\Users\Música\01 - Café & Rock #1 (50%).mp3");
    let uri = file_uri(path);
    assert!(uri.starts_with("file:///C:/Users/"));
    assert!(uri.contains("%20"));
    assert!(uri.contains("%231"));
    assert!(uri.contains("%25"));
    assert!(!uri.contains('\\'));
}

#[test]
fn split_filename_extracts_artist_and_title_when_present() {
    assert_eq!(
        split_filename(Path::new(r"C:\Music\Canserbero - Querer Querernos.mp3")),
        ("Canserbero".to_owned(), "Querer Querernos".to_owned())
    );
    assert_eq!(
        split_filename(Path::new(r"C:\Music\Ambient Track.flac")),
        (String::new(), "Ambient Track".to_owned())
    );
}

#[test]
fn filter_songs_matches_multiple_terms_across_title_and_artist() {
    let songs = vec![
        LocalSong {
            id: 1,
            path: PathBuf::from("a.mp3"),
            title: "Midnight City".into(),
            artist: "M83".into(),
            search_key: "midnight city m83".into(),
        },
        LocalSong {
            id: 2,
            path: PathBuf::from("b.mp3"),
            title: "Querer Querernos".into(),
            artist: "Canserbero".into(),
            search_key: "querer querernos canserbero".into(),
        },
    ];
    assert_eq!(filter_songs(&songs, "").len(), 2);
    let hits = filter_songs(&songs, "m83 city");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, 1);
    assert!(filter_songs(&songs, "nonexistent").is_empty());
}

#[test]
fn id3v2_text_parser_reads_utf8_title_and_artist() {
    let mut tag = Vec::new();
    tag.extend_from_slice(b"ID3\x03\x00\x00");
    let mut frames = Vec::new();
    for (id, value) in [(b"TIT2", "Bohemian Rhapsody"), (b"TPE1", "Queen")] {
        frames.extend_from_slice(id);
        let len = (value.len() + 1) as u32;
        frames.extend_from_slice(&len.to_be_bytes());
        frames.extend_from_slice(&[0, 0]);
        frames.push(3); // UTF-8
        frames.extend_from_slice(value.as_bytes());
    }
    let size = frames.len();
    tag.push(((size >> 21) & 0x7F) as u8);
    tag.push(((size >> 14) & 0x7F) as u8);
    tag.push(((size >> 7) & 0x7F) as u8);
    tag.push((size & 0x7F) as u8);
    tag.extend_from_slice(&frames);
    assert_eq!(
        parse_id3v2_text(&tag),
        Some(("Bohemian Rhapsody".to_owned(), "Queen".to_owned()))
    );
}

#[test]
fn local_player_shuffle_and_repeat_cycle_without_spawning_winrt_when_idle() {
    let mut player = LocalPlayer::new();
    player.apply_library(
        None,
        vec![
            LocalSong {
                id: 1,
                path: PathBuf::from("1.mp3"),
                title: "One".into(),
                artist: "A".into(),
                search_key: "one a".into(),
            },
            LocalSong {
                id: 2,
                path: PathBuf::from("2.mp3"),
                title: "Two".into(),
                artist: "B".into(),
                search_key: "two b".into(),
            },
        ],
    );
    let snap = player.snapshot(false);
    assert_eq!(snap.player, LOCAL_PLAYER_ID);
    assert!(
        snap.title.is_empty(),
        "nothing played yet: no current track"
    );
    assert!(snap.toggle && snap.next && snap.shuffle_enabled && snap.repeat_enabled);
    assert!(
        player.player.is_none(),
        "idle library must not instantiate MediaPlayer"
    );
    player.command(Control::Shuffle, || {});
    player.command(Control::Repeat, || {});
    let snap = player.snapshot(false);
    assert!(snap.shuffle);
    assert_eq!(snap.repeat, RepeatMode::All);
}

#[test]
fn reconcile_playback_state_keeps_playing_while_large_file_opens() {
    assert_eq!(
        reconcile_playback_state(MediaPlaybackState::None, true, true),
        (true, true)
    );
    assert_eq!(
        reconcile_playback_state(MediaPlaybackState::Paused, true, true),
        (true, true)
    );
    assert_eq!(
        reconcile_playback_state(MediaPlaybackState::Playing, true, true),
        (true, false)
    );
    assert_eq!(
        reconcile_playback_state(MediaPlaybackState::Paused, true, false),
        (false, false)
    );
    assert_eq!(
        reconcile_playback_state(MediaPlaybackState::None, true, false),
        (false, false)
    );
}

#[test]
fn persistence_restores_last_song_and_progress_even_after_empty_cold_boot_scan()
-> anyhow::Result<()> {
    use anyhow::Context;

    let state_file = env::temp_dir().join(format!(
        "muelle-local-music-test-{}.json",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let songs = vec![
        LocalSong {
            id: 10,
            path: PathBuf::from(r"C:\Music\First.mp3"),
            title: "First".into(),
            artist: "Artist A".into(),
            search_key: "first artist a".into(),
        },
        LocalSong {
            id: 20,
            path: PathBuf::from(r"C:\Music\Mix Rock Clasico.mp3"),
            title: "Mix Rock Clasico".into(),
            artist: "DJ".into(),
            search_key: "mix rock clasico dj".into(),
        },
    ];

    // Session 1: persist a song with >1h progress, shuffle, and repeat.
    let saved = PersistedPlayback {
        path: Some(r"c:\music\mix rock clasico.mp3".into()),
        position_ticks: 42 * 60 * 10_000_000, // 42:00
        duration_ticks: 78 * 60 * 10_000_000, // 1:18:00
        shuffle: true,
        repeat: PersistedRepeat::All,
    };
    saved.save_to(&state_file);

    // Session 2: cold boot with "always visible" enabled; first scan is empty, retry finds songs.
    let mut restored = LocalPlayer::with_state_path(Some(state_file.clone()));
    restored.set_persist_enabled(true);
    restored.apply_library(None, Vec::new());
    restored.apply_library(None, songs.clone());

    let snap = restored.snapshot(true);
    assert_eq!(snap.title, "Mix Rock Clasico");
    assert!(snap.shuffle);
    assert_eq!(snap.repeat, RepeatMode::All);
    assert!(
        restored.player.is_none(),
        "restoring state must keep MediaPlayer lazy until Play"
    );
    let tl = snap
        .timeline
        .context("restored timeline should be visible")?;
    assert_eq!(tl.duration.as_secs(), 78 * 60);
    assert_eq!(tl.position_at(std::time::Instant::now()).as_secs(), 42 * 60);
    assert!(tl.seekable());

    // Pre-play seeking updates saved position and persists immediately.
    assert!(restored.seek(0.5));
    let reloaded = PersistedPlayback::load_from(&state_file).context("state saved")?;
    assert_eq!(reloaded.position_ticks, 39 * 60 * 10_000_000);

    // Near-end position (<2s left) resets to 0 on next boot.
    PersistedPlayback {
        path: Some(r"C:\Music\First.mp3".into()),
        position_ticks: 299 * 10_000_000,
        duration_ticks: 300 * 10_000_000,
        shuffle: false,
        repeat: PersistedRepeat::Off,
    }
    .save_to(&state_file);
    let mut near_end = LocalPlayer::with_state_path(Some(state_file.clone()));
    near_end.set_persist_enabled(true);
    near_end.apply_library(None, songs);
    let snap2 = near_end.snapshot(true);
    assert_eq!(snap2.title, "First");
    let tl2 = snap2.timeline.context("duration kept")?;
    assert_eq!(tl2.position_at(std::time::Instant::now()).as_secs(), 0);

    let _ = fs::remove_file(&state_file);
    Ok(())
}

#[test]
fn a_saved_track_that_never_played_is_not_brought_back_or_saved_again() {
    let state_file = env::temp_dir().join(format!(
        "muelle-local-music-unplayed-{}.json",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    let songs = vec![
        LocalSong {
            id: 1,
            path: PathBuf::from(r"C:\Music\Podcast.mp3"),
            title: "Podcast".into(),
            artist: "Show".into(),
            search_key: "podcast show".into(),
        },
        LocalSong {
            id: 2,
            path: PathBuf::from(r"C:\Music\Song.mp3"),
            title: "Song".into(),
            artist: "Band".into(),
            search_key: "song band".into(),
        },
    ];
    // What older versions saved for the library's first file, offered at
    // startup and never played (#307).
    let unplayed = PersistedPlayback {
        path: Some(r"C:\Music\Podcast.mp3".into()),
        position_ticks: 0,
        duration_ticks: 0,
        shuffle: false,
        repeat: PersistedRepeat::One,
    };
    unplayed.save_to(&state_file);

    let mut player = LocalPlayer::with_state_path(Some(state_file.clone()));
    player.set_persist_enabled(true);
    player.apply_library(None, songs);
    let snap = player.snapshot(true);
    assert!(
        snap.title.is_empty(),
        "an unplayed track must not show as current"
    );
    assert!(snap.toggle, "Play still starts the library");
    assert_eq!(snap.repeat, RepeatMode::One, "settings still come back");

    player.stop_and_release();
    assert_eq!(PersistedPlayback::load_from(&state_file), Some(unplayed));
    assert_eq!(player.pick_next_index(true), Some(0));
    let _ = fs::remove_file(&state_file);
}
