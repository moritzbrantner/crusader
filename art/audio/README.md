# Crusader sound

`build.py` makes every clip in `crates/crusader-client/assets/sounds`, its `manifest.json` (what
the browser plays, how loud, how far, how often) and `CREDITS.md`.

    python3 art/audio/build.py            # all, about a minute once the recordings are here
    python3 art/audio/build.py parry step # only these cues

It needs ffmpeg, 7z, curl, numpy and scipy. The recordings (about 700 MB) are fetched on the
first run into `~/.cache/crusader-audio` (`CRUSADER_AUDIO_CACHE` moves it) and checked against
`sources.lock.json`.

- `build.py`: one recipe per cue, with its loudness and its mix settings.
- `sources.py`: where recordings come from, and their licences.
- `dsp.py`: filters, take splitting, synthesis, loudness and limiting.

Mix settings (`gain`, `reach`, `voices`, …) can be tried out directly in `manifest.json`; carry
what you keep back into the `@cue` line, because the next build writes the file again. The native
game has its own table in `crates/crusader-client/src/sound.rs`.
