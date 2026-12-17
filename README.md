<p align="center">
  <img src="https://raw.githubusercontent.com/Rhombicdodecahedron/hive/main/assets/banner.png" alt="Hive: plug Android phones in, they post your videos and slideshows to TikTok" width="100%">
</p>

<p align="center">
  <img src="https://raw.githubusercontent.com/Rhombicdodecahedron/hive/main/icon.svg" width="28" alt="" align="absmiddle">&nbsp;
  <b>Hive</b>
  &nbsp;·&nbsp; <a href="#install">Install</a>
  &nbsp;·&nbsp; <a href="#post">Post</a>
  &nbsp;·&nbsp; <a href="#several-phones">Several phones</a>
  &nbsp;·&nbsp; <a href="#plan-posts">Plan posts</a>
  &nbsp;·&nbsp; <a href="#claude-and-other-mcp-clients">MCP</a>
  &nbsp;·&nbsp; <a href="#when-tiktok-changes">When TikTok changes</a>
</p>

Hive posts to TikTok from real Android phones plugged into your computer. Give it a
video, or pictures for a slideshow, and the account to post on: it picks the phone
that holds that account, wakes it up, opens TikTok on the account, picks the files,
types the description, chooses who can see it, taps Post, and puts the phone back to
sleep.

It drives the app the way a person would, through the screen. There is no TikTok API
key, no browser profile, and nothing to run on the phone besides TikTok and a small
UI server that Hive installs by itself. Plug in a second phone and it posts for other
accounts at the same time.

<p align="center">
  <img src="https://raw.githubusercontent.com/Rhombicdodecahedron/hive/main/assets/terminal.png" alt="hive phones, hive post and a planned post in a terminal" width="100%">
</p>

## How it works

- **adb** lists the phones and runs everything that isn't the screen: reading the
  battery and the lock screen, waking the phone, pushing your files into its gallery,
  deleting them afterwards.
- **UiAutomator2** reads and taps the screen. Hive talks to
  [Appium's UiAutomator2 server](https://github.com/appium/appium-uiautomator2-server)
  directly over HTTP, without Appium itself: no Node.js, a session opens in about a
  second, and every phone gets its own server.
- **What TikTok calls things** (the Profile tab, the picker, the Post button) lives in
  one file, [`selectors.toml`](crates/tiktok/selectors.toml), not in the code.

Every step looks before it taps. When something isn't where it should be, Hive stops
and says what's left to do instead of guessing: it never taps Post with a problem
pending, and it never posts on an account other than the one you asked for.

## Install

You need **adb** (Android's platform-tools: `android-tools` on Arch, `adb` on
Debian and Ubuntu, `brew install android-platform-tools` on macOS) and Rust.

```sh
cargo install --git https://github.com/Rhombicdodecahedron/hive hive
```

On each phone:

1. Turn on **Developer options** (tap *Build number* seven times in *About phone*),
   then **USB debugging** in them.
2. Plug it in and allow this computer on the phone's screen.
3. Set the **screen lock** to *None* or *Swipe*. Hive never types a code, so a phone
   locked with a PIN, pattern or fingerprint waits until you unlock it.
4. Install TikTok, **in English**, and log in to your accounts. A phone can hold
   several accounts: Hive switches between them.

Check that Hive sees them:

```sh
hive phones
hive check          # opens TikTok and reads the account it's on
```

`hive read @yourpage` reads the account's latest videos on the phone, as a person would
scroll them: views, likes, comments, shares and saves of each, with the start of its caption.

`--text "One prompt.\n(claude + forgegui mcp)"` on `hive post` puts words on the video with
TikTok's own Text tool, for campaigns that ask for text added in the app rather than in the
edit: the first line small near the top, the lines under it smaller just below, see-through so
the video still shows.

`hive profile @yourpage --bio "Clips every day" --photo face.jpg` changes the account's bio
and profile photo from TikTok's "Edit profile" (the photo is never posted to the Story);
`--name` and `--username` change the name and the handle (TikTok allows it once every 7 and
30 days: until then hive says the date it gives). `--draft` does everything but Save, and
with none of them it only reads the name, username and bio.

`hive video @yourpage --private` sets the newest video to "Only you" (`--friends`,
`--public` the others); `--nth 3` or `--caption "The start of its caption"` picks another,
`--delete` deletes it (TikTok asks first, hive answers Delete), `--all --private` hides every
video in the Videos tab one after the other, and `--draft` stops before the last tap.

To add an account to a phone from the computer, `hive sign-in you@example.com`: Hive goes
through TikTok's "Add account" with that address, TikTok mails a code, you type it in the
terminal.

The first time, Hive installs its UI server on the phone (from an Appium install on
your computer if there is one, otherwise from the server's GitHub releases).

## Post

```sh
hive post clip.mp4 --account @yourpage --caption "What it's about #hashtags"
hive post 1.jpg 2.jpg 3.jpg --account @yourpage --title "Three things" --caption-file caption.txt
```

One video file posts a video; pictures post a slideshow, in the order you give them.
Ctrl+C stops a post at its next step, drops the half-made post and puts the phone back to
sleep; once Post is tapped it is too late. In the dashboard, a running post has a
**Cancel** button.

| Option | What it does |
| --- | --- |
| `--caption`, `--caption-file` | The description, #hashtags included |
| `--title` | A slideshow's title |
| `--sound "name"` | Searches TikTok's sounds and uses the first result |
| `--visibility` | `everyone` (default), `friends` or `only-you` |
| `--draft` | Fills everything in and leaves Post for you to tap |
| `--phone SERIAL` | Uses that phone only |
| `--at "2026-11-27 18:00"` | Plans it instead (see below) |

## Several phones

Plug them in. For each post Hive tries, in this order:

1. the phone you bound to the account: `hive bind @yourpage RFCT20X4KQB`;
2. the phones whose TikTok already showed that account;
3. every other ready phone, the ones known not to hold it last.

If TikTok on a phone doesn't have the account, Hive closes the account switcher,
remembers it, and moves on to the next phone. A phone that is posting is locked for
every other Hive process, so two posts never fight over one phone, and posts for
different phones run at the same time.

A phone can also stay on its charger across the room: `adb tcpip 5555` once over USB
(or Android's *Wireless debugging*), then `hive connect 192.168.1.20:5555`.

## New accounts

TikTok shows a new video first to people near where it was posted from, and judges a new
account in its first days: post from Switzerland and the audience is German; post on day one,
search, or post three times a day, and the account is "cooked" for good. So an account made for
an audience abroad gets two things from Hive:

```sh
hive account @newpage --new --country US --phone RFCT20X4KQB
hive region --phone RFCT20X4KQB      # does the phone look American yet?
hive warmup @newpage                 # today's scroll of For You
```

- **Its country.** Before TikTok opens on the account, Hive checks its phone in one adb
  round trip: a VPN or proxy on, no SIM card, location off, a time zone of that country. If
  one is missing, TikTok stays closed and Hive says what to change (a phone left in its own
  country places the account there). The language, mobile data and Bluetooth are advice.
- **Its warm-up** (the numbers clipping campaigns give their creators), counted from the day it
  was made. Days 1 to 3: For You only, 15 to 20 minutes, a few likes, no video. Day 4 on: one
  video a day the first week, two in the second (ten a week at most), six hours apart, with ten
  minutes of For You before and after each. Until day 30, `hive serve` scrolls each such
  account once a day, at a time of the afternoon or evening of its own. A video that comes too
  soon waits (a planned one is tried again later), never posted early.

Scrolling is a person's: each video watched a few seconds, some longer, likes spread over the
time with a double tap (which never takes a like back), LIVEs and ads swiped past. Hive never
comments, searches or follows: `hive account @newpage` says what is left to do by hand that day.

## Plan posts

```sh
hive post clip.mp4 --account @yourpage --at "2026-11-27 18:00"
hive queue                 # what's planned
hive serve                 # posts each one when its time comes
```

`hive serve` keeps running: it posts what's due, retries a post whose phone was
unplugged or locked as soon as one is back (without counting it as a failure), and
skips a post more than 6 hours late. A post that fails twice is left for you to look
at.

It also serves a dashboard at <http://127.0.0.1:7878>, with every phone's live screen,
the planned posts and what each post did, and a JSON API for your own tools:

| Endpoint | What it does |
| --- | --- |
| `GET /api/phones` | Phones, their state and the accounts seen on them |
| `GET /api/state?since={rev}&wait=25` | Everything the dashboard shows; with `since`, answers as soon as something changes |
| `POST /api/uploads?name={file}` | Upload a video or picture (raw body); answers its `path` for a post |
| `POST /api/posts` | Post now: `{"account", "files", "caption", "visibility", "draft"}` → a job |
| `POST /api/queue` | Plan a post: the same, plus `"at"` |
| `GET /api/jobs/{id}` | What a post did, line by line, and its result (on failure, `"waiting": true` when a phone coming back would fix it) |
| `POST /api/jobs/{id}/cancel` | Stop a post at its next step (never once Post was tapped) |
| `POST /api/phones/{serial}/check` | Read the account TikTok is on |
| `GET /api/phones/{serial}/screen.png` | The phone's screen |
| `GET /api/phones/{serial}/screen.xml` | The screen's elements as XML |
| `POST /api/accounts/{account}/read` | `{"max": 30}`: read the account's latest videos on a phone → a job whose result has their `posts` |
| `POST /api/accounts/{account}/profile` | `{"bio", "photo", "draft"}`, each optional: change the bio and the photo (a `path` from `/api/uploads`) → a job whose result has the profile `before` and `after`; with neither, only reads it |
| `POST /api/phones/{serial}/sign-in` | Add an account: `{"email"}`, up to TikTok asking for the code it mailed → a job |
| `POST /api/phones/{serial}/sign-in-code` | `{"code"}` → a job whose result is the `account` now signed in |
| `POST /api/phones/{serial}/tap`, `swipe`, `key`, `text` | A hand on the phone: `{"x", "y"}`, `{"x1", "y1", "x2", "y2", "ms"}`, `{"key": "back"}` (or `home`, `enter`, `erase`), `{"text"}`; refused while a post runs on it |

`hive serve` listens on 127.0.0.1 only: anyone who can reach it can post on your
accounts.

## Claude and other MCP clients

`hive mcp` serves Hive's tools over MCP, so an assistant can see your phones, post, plan
posts and follow them. It starts `hive serve` by itself when it isn't running.

```sh
claude mcp add hive -- hive mcp          # Claude Code
```

For Claude Desktop, add it to `claude_desktop_config.json`:

```json
{ "mcpServers": { "hive": { "command": "hive", "args": ["mcp"] } } }
```

| Tool | What it does |
| --- | --- |
| `hive_phones` | The phones, whether each can post, and the accounts seen on them |
| `hive_post` | Post a video or a slideshow now; returns a job |
| `hive_job` | Follow a job until it's done, line by line |
| `hive_plan`, `hive_queue` | Plan posts, list them |
| `hive_cancel` | Remove a planned post, or stop one that is being posted |
| `hive_check` | Read the account TikTok is on, on one phone |
| `hive_transcript`, `hive_frames`, `hive_make_clip`, `hive_make_clips` | With the `studio` feature: [make the clips](#make-the-clips-optional) |

## Make the clips (optional)

Built with the `studio` feature, Hive also makes the clips: give it a long video, and an
LLM reads its transcript, picks the moments worth a clip, looks at their frames, and
ffmpeg cuts them into vertical 1080×1920 clips, the hook written on top and the words
underneath as they are said. It needs **ffmpeg**.

```sh
cargo install --git https://github.com/Rhombicdodecahedron/hive hive --features studio
hive clips auto video.mp4             # clips and their captions.md in video-clips/
```

Set it up in `~/.config/hive/config.toml`. Keys never go in the file, only the name of
the environment variable that holds them:

```toml
[studio]
llm = "openai"                        # any OpenAI-compatible server, or "anthropic"
base_url = "http://localhost:11434/v1" # Ollama here; default https://api.openai.com/v1
model = "qwen2.5vl:7b"                # one that sees pictures, to judge the frames
transcriber = "elevenlabs"            # ELEVENLABS_API_KEY, or "whisper" (whisper.cpp)
language = "fr"
count = 6                             # clips per video (0: as many as are worth it), 15 to 40 s
guidelines = "Hashtags: #gta6 #gta6fr. Address the viewer informally."
```

With `llm = "anthropic"` the key goes in `ANTHROPIC_API_KEY`; for OpenAI, in
`OPENAI_API_KEY` (Ollama needs none). With `llm = "claude"`, hive asks `claude -p` (Claude
Code, signed in once with your Claude subscription: no API key), with `model = "sonnet"` or
`"opus"`. `clip_transcriber = "elevenlabs"` next to `transcriber = "whisper"` finds the
moments on a free whisper.cpp transcript, then pays ElevenLabs only for the clips' own parts,
for the words shown on them. `whisper_url = "http://saturn:8178"` sends the audio to
whisper.cpp's `whisper-server` on another computer, one with a GPU, instead of running
`whisper-cli` here. Start it with `--dtw large.v3.turbo -nfa` (the `--dtw` preset of its
model): whisper's own word times put a whole sentence on one instant, often before it is
said, and the subtitles run ahead of the voice; aligned times keep them on it. With `transcriber = "whisper"`, set
`whisper_model` to a ggml model file for `whisper-cli`. A video that already has its
`<name>.words.json` next to it (`[{"w", "s", "e"}]`) isn't transcribed again.

Three scouts read the transcript at the same time, each from its own angle: surprises and
reactions, stakes with an outcome, what people comment and share. A conductor then sees all
they found at once, with the account's guidelines (and what its numbers say, from Clipdeck),
and chooses which moments become clips and in which order, each with why; the rest is left
out with why too (`events.jsonl`, role `chef`). `scouts = 1` (or `--scouts 1`) is one reader
who looks for everything, without a conductor.

Each clip's punch line (the line people would quote: the punchline, the cry, the verdict) is
written big over the game as it is said, popping in, the captions it repeats hidden meanwhile;
`punchline = false` (or `--no-punchline`) leaves only the captions. `teasers = 2` (or
`--teasers 2`) also makes up to two stories told over two clips, `NN-story-part1.mp4` and
`NN-story-part2.mp4`: part 1 builds the stakes and stops right before the outcome, part 2
replays its last seconds and shows it. Clipdeck posts part 2 only after part 1.

The words that carry a clip (a name, a number, the key word) are in red in its captions;
hesitations ("euh", "hum") are left out of them. `vocabulary = ["skeesox", "Schedule I"]`
spells names the transcriber can't know as you want them, whatever it heard.

Each clip is edited, not only cut, the way clippers and OpusClip do it: the frame punches in
and out on the cuts so a shot never sits still for long, it pushes in on the game's peak, the
webcam pushes in on the streamer's face on a reaction (named by the LLM, or seen moving on the
webcam), a jump scare shakes, a game too dark for a phone is brightened, and each line of
captions pops in. A clip stays one stretch of the video a viewer can follow (two parts at
most, a few seconds skipped). `pauses = true` also cuts the dead air between lines, for talk
(a podcast): on gameplay every cut shows as a jump. A sound
goes under each of these (a whoosh on a cut, a pop on the punch line, a hit on the peak, a
bass on the payoff) when a sound kit is in `<data>/sounds` (or `sounds = "<folder>"`): a
folder with a `sounds.json` in the format of the [SFX Kit](https://github.com/wyzowl/sfx-kit)
(CC0), which works as it is:

```sh
git clone --depth 1 https://github.com/wyzowl/sfx-kit ~/.local/share/hive/sounds
```

`montage = false` (or `--no-montage`) makes the plain cut.

On a stream, the chat's reactions reach the LLM as people writing (one spammer isn't the
chat), how far above the usual of that hour, and what kind of reaction it was (laughing,
shock, hype, asking for a clip), read from French and English words and emotes.

A stream's clips (`--stream skeesox --webcam 0.7,0,0.3,0.3`) put the streamer's webcam on
top, cut from where it sits in the video, the game under it, the channel's address sliding in
for the first seconds and a two-second card to follow it at the end; never a face or a
picture in that banner. `--cams auto` has the LLM find the cameras on the players itself (a
duel between two creators gets both faces side by side on top, a video without any keeps the
usual look), kept in `<name>.cams.json`; boxes by hand go `--cams "0.02,0.7,0.2,0.25;0.78,0.7,0.2,0.25"`.
Without `--stream`, nothing is added at the start or the end.

`--template look.json` draws the clip as drawn by hand instead (what Clipdeck's zoning makes):
video zones cut from boxes of the source and placed anywhere on the 9:16 frame, pictures with
their transparency, where the hook and the captions go and their colours, a zone for the chat's
messages of the moment (from `<name>.chat.json`), a banner sliding in at the start, an end card,
and a short sound at the start. See `crates/studio/src/template.rs` for every field. A `<name>.chat.json` beside the video (`[{"t", "user", "text"}]`, the
chat replay) shows the LLM where the viewers reacted.

What the LLM looks for is written in [`prompt.rs`](crates/studio/src/prompt.rs): something
that visibly happens and pays off inside the clip, a comparison players recognise, a
secret only when it's found. Moments too dark to see are left out before any LLM sees
them. `--rules-file rules.md` picks with other rules instead, and `--guidelines "…"` replaces
the account's own: what a program comparing versions of the rules (Clipdeck) hands over, and
`hive clips pick` tries them on a video without cutting anything.

| Command | What it does |
| --- | --- |
| `hive clips auto <video>` | All of it: transcript, moments, frame check, clips |
| `hive clips pick <video>` | Only the moments the LLM would cut, as one line of JSON |
| `hive clips transcript <video>` | The timed transcript, transcribed first if needed |
| `hive clips frames <video> 12:03-12:30` | Frames across those parts, as one picture |
| `hive clips make <video> 12:03-12:30,13:10-13:20 --hook "…" -o clip.mp4` | Cut one clip by hand |

No LLM set up? Over MCP, the assistant picks the moments itself: `hive_transcript`,
`hive_frames` (it sees the picture), then `hive_make_clip` for each one.

## When TikTok changes

TikTok updates its app often, and a renamed button is what breaks first. The fix is a
file, not a release:

1. `hive screen --xml` saves every text, description and id on the phone's screen.
2. Copy the key that broke from [`selectors.toml`](crates/tiktok/selectors.toml) into
   `~/.config/hive/tiktok.toml` (only the keys you change) and fix it.
3. Please open an issue or a pull request with the fix, so everyone gets it.

`hive paths` shows where Hive keeps its config and data. `HIVE_HOME=<dir>` puts both
in one folder.

## Before you use it

Automating an account goes against TikTok's terms, and TikTok may limit or ban
accounts that post this way. Hive posts at a human pace and only what you give it,
but the risk is yours: use it on accounts you can afford to lose.

## Building

```sh
cargo build --release
cargo test
```

The workspace has one crate per part: `hive-core` (phones, accounts, posts and which
phone posts for which account), `hive-adb`, `hive-uia2` (the UI server), `hive-tiktok`
(the app's flows, tested against a pretend TikTok), `hive-studio` (the clips, behind the
`studio` feature: `cargo test --all-features`) and `hive` (the command line, the queue
and the dashboard).

## Contributing

Fixes for a TikTok update are the most welcome: see *Fixing a selector* in
[CONTRIBUTING.md](CONTRIBUTING.md). The rules for code, and for coding agents working on
the repository, are in [AGENTS.md](AGENTS.md). Security problems:
[SECURITY.md](SECURITY.md).

## Licence

MIT or Apache-2.0, at your option. The UiAutomator2 server Hive installs on phones is
Appium's, under Apache-2.0.
