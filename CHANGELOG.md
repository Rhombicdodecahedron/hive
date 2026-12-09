# Changelog

What changed for people using hive, newest first. `hive --version` and `GET /api/version` say
which release and commit is running.

## 0.3.1 (2026-12-09)

- A template's chat scrolls like a real one: each message comes in on the bottom row and the
  newer ones push it up until it leaves (it used to stay on a fixed row).

## 0.3.0 (2026-12-09)

- A clip's look drawn by hand: `hive clips auto --template look.json` places video zones (a
  webcam, a guest's camera, the game) taken from boxes of the source, pictures (a logo), the hook
  and the captions with their style, the chat's messages of the moment, a banner sliding in at
  the start, an end card and a short sound (`pop`, `whoosh`, `ding` or a file). Zones marked
  `auto` get the cameras the LLM finds.

## 0.2.0 (2026-12-09)

- The players' cameras on top of a clip: `hive clips auto --cams auto` lets the LLM find them,
  two cameras go side by side; `--stream` is only the Twitch part now.
- Other rules to pick moments with (`--rules-file`, `--guidelines`), and `hive clips pick` to try
  them without cutting anything.
- Posting: a post left half made is kept in TikTok's drafts when TikTok asks; the hashtag list is
  closed when it covers the middle of the post screen; no Back out of the post screen while it
  settles; the screen of a post that went wrong is kept in `screens/` in the data folder.
- `GET /api/version`.

## 0.1.0

- Posting from plugged-in phones, the queue, `hive serve` and its dashboard, `hive mcp`, and the
  studio (`hive clips`).
