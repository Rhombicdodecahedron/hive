# Changelog

What changed for people using hive, newest first. `hive --version` and `GET /api/version` say
which release and commit is running.

## 0.32.0 (2026-12-31)

- Two-part stories: part 1 opens on the obstacle, not on the way there, and part 2 stands on its
  own with its own description (it said "part 2 is coming" on part 2 itself). On a real page the
  part 1 that opened on a ride had 1,000 views, its part 2 opening on the vault 100,000.
- Tricks and secrets people can try, shown working, rank higher: they are the ones saved and sent.
- Titles in the first person are allowed again: 0.31.0 refused them on four clips' numbers, and the
  next ones did as well as the others.

## 0.31.1 (2026-12-31)

- TikTok's new picker: its Next no longer says how many files are picked ("Next (1)" became
  "Next"), and every post stopped there. The picks are counted by the numbers in the circles.
- "couldn't read which account TikTok is on": after a post stopped half-way, TikTok's banner
  "Continue editing this post?" covers the handle. The post goes to the drafts, the banner away.
- The screen kept when a post fails also holds what lies over TikTok.

## 0.31.0 (2026-12-30)

- Titles are told from outside: a title in the first person ("Je vole leur hélico") is refused and
  the clip keeps the one it came with. On a real page those had 1,050 views, the others 4,900. The
  director looks for an obstacle people can see and a question they want answered.
- Every other game clip plays plain: its title and its cut are directed, no effects. The clips'
  numbers will say whether the effects are worth it. `hive clips remake --direct --light` too.
- Hashtags: the ones an account's rules only offer ("one of (#police, #avion)") or forbid
  ("never #fyp") were all added to every post, 16 tags instead of 5. They no longer are.
- A comment on the picture stays off what the game writes there (a medal, a timer).

## 0.30.2 (2026-12-27)

- "couldn't read which account TikTok is on": a profile drawn without its name and handle stays so
  until TikTok restarts, so it is restarted and read again. A post was put off over it.

## 0.30.1 (2026-12-27)

- A post stuck on the way (no Next button, an editor that doesn't open, an element gone) is made
  once more from a fresh TikTok, as long as Post was never tapped: nothing can go out twice.
  Before, it was left on the phone for a person.
- A post's report says whether Post was `tapped`.
- "stale element reference" on the profile's handle: it is read again.
- TikTok's tabs not found: a Back closes what covers them, then TikTok is restarted once more.
- The phone's screen is kept when TikTok doesn't open on the account either.

## 0.30.0 (2026-12-23)

- A director stages each game clip (`stage.rs`): dead stretches sped up, the instant worth
  seeing twice played again slowly, the picture held on a surprise, short comments on screen,
  a title that leaves the outcome open, a later start and an earlier end. Clips last 18 to 28 s.
  On a real page most viewers left in the first two seconds, whatever the clip.
- A game without a camera fills the screen down to where TikTok writes the description, the
  picture following the action; the title leaves after 3.4 s. Cameras and templates keep
  their look.
- `hive clips remake --direct` stages clips already made.
- A pause after a little word ("du mal à… courir") no longer ends a sentence.

## 0.29.1 (2026-12-22)

- Of a clip's first cut and its recut, the one its viewer liked more goes out: a recut at 6/10
  no longer replaces a first cut at 7.

## 0.29.0 (2026-12-22)

- A clip ends on its last sentence. Hive always played 1.2 s past the end: in a video already
  edited tight, that was the start of the next sentence, often on another scene, and nearly
  every clip of four GTA videos ended that way. Now a part never ends mid-sentence, the
  reaction plays out only in the silence after the last word, and a cut to the next scene
  ends the part it falls in; no flash of the scene before either.
- Every genre: a clip its viewer would watch through (6/10 or more) is kept even when they
  still name something missing; when the recut does worse than the first cut, the first cut
  comes back; a title that promises more than the clip shows is replaced on a kept clip too.
- The game fills more of the screen (55 % rather than 44 %), and the captions sit above where
  TikTok writes the account's name and the description.
- A stream's end card stays 1.3 s rather than 2.

## 0.28.0 (2026-12-18)

- Fewer good clips left out, from the reasons on a real GTA 6 page (19 of 25 cut moments
  lost in two videos):
  - a part never starts in the middle of a sentence: its start goes back to where the
    sentence began (a pause, a full stop), up to 6 s and never into the part before;
  - a game's editor and viewer are told that "lui" or "eux" about a guard on screen is no
    loose thread, only what a viewer would really trip on;
  - the editor's last recut is kept unless it drops the clip, for every genre: the viewer
    still watches what is made;
  - a viewer who finds the title promises what isn't shown ("trois tirs silencieux" with a
    shotgun) writes the title the clip delivers, and the clip is made again with it rather
    than left out.

## 0.27.1 (2026-12-18)

- A filmed video's clips aren't read like a stream's: the editor and the viewer are told the
  picture carries the story (an action under way at the start, a person never named is fine),
  the editor's last recut is kept unless it drops the clip, and a viewer's "fix" at 6/10 or
  more on the last look keeps it. On a WhistlinDiesel vlog, four clips of five were left out
  before.

## 0.27.0 (2026-12-18)

- Clips of filmed videos (a vlog, cars, a challenge), not only games: `--genre irl` picks the
  moments with rules of their own (the setup, the payoff on camera, the reaction; never the
  intro, the outro or a sponsor read) and writes the captions around the creator and the
  subject rather than a game.
- `--aim` (on `auto` and `remake`): the vertical slice follows the main subject across the
  frame, one look of the LLM at the clip's frames every 1.5 s, held still unless the subject
  moves a fair way; the picture is taller for it, about half the frame's width.
- `--language` on `auto` and `pick`: the video's language for the transcriber, in place of
  `studio.language` (an English video on a French setup).

## 0.26.0 (2026-12-17)

- `hive clips remake` takes `--template`, as `auto` does: a clip made again for an account
  with a look drawn by hand keeps that look. Clipdeck's montage view remakes one clip at a time
  this way.

## 0.25.1 (2026-12-17)

- With the conductor, each moment keeps the number the scouts gave it through every step in
  `events.jsonl`, so a page can follow it from proposal to clip.

## 0.25.0 (2026-12-17)

- Studio: three scouts read the video at the same time, each from its own angle (surprises
  and reactions, stakes with an outcome, what gets shared), and a conductor chooses among all
  they found with the account's guidelines and numbers, saying why for each moment kept or
  left out. `--scouts 1` (or `studio.scouts = 1`) for one reader as before.

## 0.24.0 (2026-12-16)

- New accounts for an audience abroad. `hive account @page --new --country US` records the
  day it was made and its country. Before TikTok opens on it, its phone is checked (a VPN or
  proxy on, no SIM, location off, a time zone of that country); `hive region` shows what is
  missing. A phone that doesn't pass keeps TikTok closed, so the account isn't placed at home.
- Its warm-up: `hive warmup @page` scrolls For You like a person (watching, a few likes with a
  double tap, LIVEs and ads swiped past), and `hive serve` does it once a day until day 30.
  No video before day 4, then one a day the first week, two the second, six hours apart, with
  ten minutes of scrolling before and after each. A video that comes too soon waits. Hive never
  comments, searches or follows: `hive account` says what is left to do by hand.
- API: `GET` and `POST /api/accounts/{account}/warmup`.

## 0.23.0 (2026-12-16)

- Smaller words on the video, so the faces and the action stay visible: the first line of
  `--text` is the hook, made smaller with a pinch and put near the top; the lines under it
  are a note, smaller still, just below. Both in the see-through look, without the white box.

## 0.22.1 (2026-12-16)

- The words on the video go up near the top, where they hide nothing of it, instead of the
  middle where TikTok drops them.
- `hive video --delete` goes through TikTok's real Delete sheet ("Restore post within 30
  days"), checked on a phone.

## 0.22.0 (2026-12-16)

- Words on the video, put with TikTok's own Text tool in its white box look (`hive post
  --text`, `"text"` in the API): what campaigns ask for, instead of words burnt into the edit.
  Long lines are broken short to stay clear of the buttons on the right. A post whose words
  couldn't go on isn't posted.

## 0.21.0 (2026-12-16)

- `hive video` changes who can see one of an account's videos (`--private`, `--friends`,
  `--public`) or deletes it (`--delete`, through TikTok's own question), found by its place
  (`--nth`, newest first) or the start of its caption (`--caption`); `--all --private` hides
  every video in the Videos tab. "Only you" goes the short way when it can (a long press on
  the video in the profile's grid, "Make private"), otherwise through the video's Share sheet.
  The API has the same: `POST /api/accounts/{account}/video`.
- `hive profile` changes the name (`--name`) and the handle (`--username`) too, and says
  when TikTok won't allow it yet (once every 7 and 30 days) or the handle is taken.

## 0.20.0 (2026-12-15)

- `hive clips auto` writes each agent's step in `events.jsonl` beside the clips, one JSON line
  each: a moment proposed (the searcher), judged and kept or left out with why (the judge),
  recut (the thread), made (the edit), watched (the viewer: what they understood, what they
  missed), set aside. Each line names the moment (its number among those proposed), who did
  the step and the LLM behind it, for a page to follow the run and runs to be compared.

## 0.19.0 (2026-12-15)

- Clips are edited, not only cut: the frame punching in and out on the cuts and every few
  seconds, a push in on the game's peak, the webcam pushing in on the streamer's face on a
  reaction (the LLM's, or where the webcam moves most), a shake on a jump scare, dark games
  brightened, captions popping in line by line. The silences between lines are cut only with
  `studio.pauses = true` (talk, a podcast): on gameplay every cut shows as a jump.
- Every finished clip is watched by a viewer who never saw the stream (frames through it and
  its words, nothing else): what they missed (the arrest the title promises, a jump they can't
  explain, an end before the outcome) goes back to the editor, who recuts it from what is said
  around it, and the viewer watches again; still not followed, the clip goes to
  `_mis-de-cote/` with what the viewer said, for a person to judge.
- Parts a few seconds apart play through, and the LLM is asked for one continuous stretch,
  two parts at most: on gameplay every jump shows.
- Sounds under the edit (whoosh on cuts, pop on the punch line, hit on the peak, bass on the
  payoff, a shimmer on the end card) from a sound kit in `<data>/sounds`: the SFX Kit (CC0)
  works as it is. `studio.montage = false` or `--no-montage` for the plain cut.
- Punch ins change the framing between two words, never in one. The second look cuts a clip
  over 40 s toward a turn around its 15th and 30th seconds, and keeps its first line from
  repeating the hook.
- Clips made with a template (Clipdeck's Apparence) get the edit too: the game's place
  punching in, dark games brightened, the camera pushed in on where the face moves most, and
  the kit's sounds.
- A template's end card can be drawn instead of a picture: the game's last frame darkened,
  a line ("Rejoins-nous sur Twitch") and the channel in a pill of the account's colour
  (`outro.follow = {line, channel, colour}`).
- `hive clips remake <moments.json> --video <long video>` makes a run's clips again with
  today's edit, without asking the LLM again.

## 0.18.1 (2026-12-15)

- Two moments the second look recut onto the same scene make one clip, not two.

## 0.18.0 (2026-12-15)

- The words that carry a clip (a name, a number, the key word, up to 4, picked with the
  story) are in red in the captions wherever they show.
- Captions leave out hesitations ("euh", "hum", "uh"); the voice keeps them.
- `studio.vocabulary = ["skeesox", "Schedule I"]` (or `--vocabulary`): names a transcriber
  can't know are spelt that way in the captions, a word one or two letters off taking the
  spelling.

## 0.17.1 (2026-12-15)

- A teaser is looked at before it is made, on frames of both parts: left out when part 2
  follows other people (a compilation's next streamer) or part 1 already shows the outcome;
  part 1 cut back to just before the outcome when that is enough. Part 2 always opens on the
  last 3 seconds of part 1.

## 0.17.0 (2026-12-15)

- The clip's punch line is written big over the game as it is said, popping in, the captions
  it repeats hidden meanwhile (`studio.punchline`, on by default; `--no-punchline`).
- Two-part teasers: `studio.teasers = N` or `--teasers N` also makes up to N stories told over
  two clips (`…-part1`, `…-part2`), part 1 stopping right before the outcome, part 2 replaying
  its last seconds and showing it.
- The chat's reactions count people, not messages, against the usual of that hour, and say
  what kind of reaction it was (laughing, shock, hype, asking for a clip), in French and
  English.

## 0.16.2 (2026-12-15)

- Subtitles stay on the voice with a whisper-server transcript: its word times put a whole
  sentence on one instant, often a second or two before it is said. A server started with
  `--dtw large.v3.turbo -nfa` aligns each word on the sound, and Hive takes those times.

## 0.16.1 (2026-12-14)

- The bio is read once "Edit profile" stops changing: it opens on the bio the app kept, which
  may be an old one, and shows the real one a moment later.

## 0.16.0 (2026-12-14)

- `hive profile @account --bio "…" --photo face.jpg` and `POST /api/accounts/{account}/profile`
  change an account's bio and profile photo from TikTok's "Edit profile", on a phone that holds
  it. The photo is the account's only: "Post this photo to Story" is unticked if TikTok ticked
  it. `--draft` types and picks everything, then cancels; with neither, the name and bio are
  read.
- TikTok 47 has a pencil instead of the "Edit profile" button: the handle hidden behind a
  made-up "@user…" is read from "Edit profile" again.

## 0.15.2 (2026-12-14)

- The switch to the next moment of a compilation is found through a crossfade too: the camera's
  box is compared with how it looked inside the moment, not frame by frame, so a half-second
  fade to another streamer no longer slips through and ends the clip on their scene.

## 0.15.1 (2026-12-14)

- A clip of a compilation stays on its own moment: the end (and the start) is cut back where the
  streamer's camera changes completely, so a clip no longer finishes on the next streamer's
  scene for a second or two.
- The streamer's webcam is blurred inside the game below it: on a stream layout the face was
  shown twice, once on top and once small inside the game.

## 0.15.0 (2026-12-14)

- The camera is checked on each clip's own frames. A camera found across a long video (asked
  once, on four frames of it) was put on every clip; in a compilation of streamers, or after a
  cut to an ad or a menu, the top of the clip showed a box of game instead of a face. Now the
  LLM looks at that box at four moments of the clip: seen in fewer than 3, the clip looks for
  the camera where it moved (another streamer's), or is made without one, the game taking its
  place. Kept in `<video>.camcheck.json` and `<video>.clipcams.json`.

## 0.14.1 (2026-12-13)

- Whisper no longer fills minutes with the same line: whisper-server is asked to try again
  hotter when it loops, without leaning on the last window's words and without made-up words
  in the silences (`whisper-cli` the same with `-mc 0 -sns`). On a 2-hour stream, 4 words in
  10 were a repeated line ("c'est magnifique ce que je viens de voir"), and the clips were
  picked from it. A saved transcript that still repeats itself (over 15%) is transcribed again.
- What is left of a loop reaches the LLM as `[speech not understood]`, not as words someone
  said ten times.
- The last look at each clip also sees the screen where each part starts and ends: a part no
  longer starts or ends in the middle of a chase, a fight or a fall, nor jumps to another scene
  while one is under way. The second look is asked the same. It says what is on screen at
  every start and end of a part; one with an action under way (a monster running at them, a
  fall) makes the clip loose even when its words are calm. Those frames are bigger.

## 0.13.1 (2026-12-13)

- A camera's box (found by the LLM, drawn by a person or given with `--webcam`) is moved onto
  the overlay's own edges before the clip is cut: a box a few pixels off showed a band of the
  game beside the streamer. Read on five frames, kept in `<video>.edges.json`; a camera with no
  clear edge keeps its box.
- A sound TikTok puts on a video by itself (some accounts get one on every video) is taken off
  with the ✕ beside it when the post asked for none: the clip keeps its own sound. When it
  can't be taken off, the post stops before Post and says so.
- Before saying an account isn't on a phone, the account switcher is opened a second time: a
  pop-up or another app over TikTok hid accounts that were there, and posts waited for nothing.
- Videos hive pushed to a phone and never deleted (a post left for a person, a post cut short)
  are deleted a day later, at the next post on that phone. Only hive's own files, in
  `/sdcard/Movies/hive/` and `/sdcard/Pictures/hive/`.

## 0.12.1 (2026-12-12)

- `hive clips` makes clips people can follow: each one tells a small story with a thread, its
  start says what is going on, and no line talks about something the clip doesn't show
  ("c'est incroyable ce que je viens de voir" without what was seen). After the second look, a
  last look reads each cut as its viewer hears it, part after part, with the two minutes said
  before it: a line about something missing, a reaction to a part that was cut or a question
  left open gets the cut recut (from earlier, a part taken back, a later end), checked again,
  and left out when it still doesn't hold. One more LLM call per kept clip.
- A hook's emoji are left out of the picture (the font has none: they showed as empty boxes);
  the LLM is asked for hooks without them.

## 0.11.5 (2026-12-11)

- A video's analysis is read box by box, no pictures: TikTok draws that screen and declares its
  words to Android only once a screen reader was on while someone connected to its
  accessibility, so hive turns the phone's TalkBack on for five seconds (ten on a retry),
  connects its UI session anew meanwhile (`Ui::reconnect`), puts every setting back as it was (and clears what TalkBack leaves on
  top), then reads each tab scrolled down. Besides the key metrics and traffic: the average
  share watched, the second most viewers stop at, the second most like it at, searches, total
  viewers, new viewers and followers' shares, gender, ages and locations. Pictures read by the
  studio's LLM remain for a phone without a screen reader.

## 0.10.1 (2026-12-11)

- Reading an account's videos found none since TikTok stopped writing the views beside the
  icon under one's own video ("See who viewed your posts" now): the views come from the
  profile's grid, else from the video's analysis, and stay unknown (`null`) rather than
  wrong when neither says them.

## 0.10.0 (2026-12-11)

- Reading an account's videos can open each one's "Video analysis" too (`hive read
  --insights N`, `"insights": N` in `POST /api/accounts/{account}/read`): that screen is drawn
  with no text in its XML, so hive keeps pictures of it (the top, then scrolled twice) and,
  once the phone is free, the studio's LLM reads total play time, average watch time, watched
  to the end, new followers, the video's length, traffic sources, followers' share and
  search queries. They come back as `insights` beside each video's counts.

## 0.9.4 (2026-12-11)

- `hive screen --watch` saw every screen as empty (it looked for `<node` elements, the phone
  names them by class) and so never kept one: it keeps them now.

## 0.9.3 (2026-12-11)

- `hive screen --watch` keeps a screen that never stops moving too (a video playing), two
  seconds after it appeared, and says when it starts watching.

## 0.9.2 (2026-12-11)

- When the phone's UI server stops at once, the error says why Android stopped it.
- `hive setup` installs the UI server again when it is there but won't start (it only
  installed a missing one before, so its own advice did nothing).

## 0.9.1 (2026-12-11)

- `hive screen --watch NAME` keeps every new screen while you use the phone, until Ctrl+C:
  its XML and its picture, `NAME-01`, `NAME-02`… in `screens/` (or `--out`). Doing a flow
  once by hand is enough to write it.

## 0.9.0 (2026-12-11)

- A clip can open on its peak: when the payoff is an instant (a jump scare, a scream, a crash),
  the second look asks to show 1.6 s of it first, then the story from its setup. Never for a
  punchline or a twist, which it would spoil.
- The description starts with what people type to find the clip (the game and the kind of
  moment), as TikTok's search reads it; the hook may open on the game's name.
- Hashtags put in order: 3 to 5 (the game, the kind of moment, a broad one, the account's
  own), the account's own always in, doubles and empty tags (#fyp, #pourtoi, #viral) out.
  Said even with an account's own prompt.
- Clips end on the reaction, never on a goodbye, so they loop back to their start.

## 0.8.2 (2026-12-11)

- `hive clips` says which config file its `[studio]` settings come from, names a key there
  that isn't a setting (a misspelt `whisper_url`), and says so when the transcription will run
  on this computer for want of `whisper_url`.

## 0.8.1 (2026-12-10)

- One camera on screen at a time: while the streamer's face or camera is shown big, the
  camera leaves its own place.
- Another voice is easy to tell apart: its whole caption line, the word being said included,
  in its own colour (cyan, pink, green), never the colour of the main voice's highlighted word.

## 0.8.0 (2026-12-10)

- Clips end cleanly: never in the middle of a word, the last part runs 1.2 s more so the
  reaction plays out, and the sound fades out over the last half second. The LLM is told to
  end once the reaction has settled and to take the time the story needs; clips may now run
  18 to 55 s (`min_seconds`, `max_seconds` in `[studio]` still choose).
- "face" shows the streamer's face big in the middle of the screen, as tall as the LLM decides
  for that moment (`size`, 0.35 to 0.95 of the screen: about 0.9 for a scream, 0.45 for a look
  into the camera), cut around the face.

## 0.7.0 (2026-12-10)

- A first look at the whole video before anything is picked: frames across it, its title and
  its start tell the LLM what it is (the game and its genre, who plays, the mood) and what a
  good moment is in it, a scare in a horror game, a clutch in a shooter. Kept in
  `<video>.about.txt` and given to every later question.
- The camera of a template (cam, guest) is cut around the face: the LLM finds it once per
  camera box (`<video>.faces.json`), and the cut follows it instead of the middle of the box.
- A new effect, "face": the camera pushes in on the streamer's face while they react, look into
  the camera or scream. The second look now places the effects from the frames it sees (a
  "scare" on the jump scare, then a "face" on the scream), four at most.
- TikTok's made-up "@user…" handle right after switching accounts: TikTok is restarted once to
  get the real one back before the post waits.

## 0.6.0 (2026-12-10)

- What the audience already picked goes into the transcript the LLM reads: the clips the
  stream's viewers made on Twitch (`<video>.clips.json`) and the parts of a YouTube video
  watched again the most (the heatmap in `<video>.meta.json`), like the chat's reactions.
- A second look at each moment before it is made: the LLM sees frames across it and around it
  (from 20 s before to 15 s after) with what was said and done there, keeps it only when it
  tells a story whose payoff is inside, cuts it again from its setup to the reaction, and
  scores its hook, story, emotion and whether it stands alone. Moments under 5.5/10 are left
  out, the best are made first. It replaces the old frame check (one LLM call a moment, 16 at
  most).

## 0.5.2 (2026-12-10)

- A video longer than 15 minutes is transcribed ten minutes at a time, saying "transcribing
  part N of M": a long stream no longer looks stuck while whisper works, and Clipdeck shows how
  far it is.

## 0.5.1 (2026-12-10)

- A clip with a zoom never ended: ffmpeg's zoompan, placed after an overlay, ignored the
  timestamps and kept making frames, so `hive clips auto` seemed stuck on its first clip. The
  zoom is now the frame 12 % closer, faded in and out over the peak.
- Every clip's encode stops at its own length plus the end card and a second, whatever a
  filter does.

## 0.5.0 (2026-12-10)

- Picking moments hears the video: the loudness, second by second, marks where the sound
  jumps (a scream, a burst of laughter, a jump scare) as `[loud]` lines in the transcript the
  LLM reads (kept beside the video in `<name>.loud.json`).
- A stream (a video with its chat replay) gets rules of its own on top of any prompt: a clip
  tells a small story (setup, rise, peak, reaction), and what makes one (a scare, a fit of
  laughter, a fail or a clutch, the streamer and the chat, players squabbling).
- Effects the LLM places at a moment's high points, in a template's clips: a slow zoom on the
  peak, the streamer's camera shown big while they react, a shake and a flash on a jump scare.
- A template's hook stays 3.5 s by default (`hook.seconds`, 0 for the whole clip), and where two
  parts meet there's a short white flash and a soft whoosh (`cuts = "none"` to turn it off).
- Captions take a colour per voice when the transcriber tells voices apart: ElevenLabs is now
  asked who speaks, and each clip's parts are transcribed again together, in one request, so a
  voice keeps its colour throughout. The one who speaks most stays white. With
  `studio.transcriber = "whisper"` and `studio.clip_transcriber = "elevenlabs"`, the long video
  is read for free and only the clips are paid for.

## 0.4.1 (2026-12-10)

- `hive clips auto --keep-dark` (or `studio.keep_dark`) makes dark moments too, for a horror
  game: nothing is left out for being dark, by the brightness or by the LLM's look.
- Without it, only black frames count as dark: a frame is judged by its brighter part, so a dark
  corridor lit by a lamp is kept (it used to go with an average brightness under 38).
- When every moment found is left out, hive says so ("no clip made…") instead of failing to
  write `moments.json` in a folder that was never made.

## 0.4.0 (2026-12-09)

- Posting: when TikTok asks, once Post is tapped, to confirm posting to everyone, hive confirms
  (it used to wait on that dialog and report that TikTok stayed on the post screen). Only a
  question naming everyone or public counts; a draft never gets there.
- Templates get styles: Inter and Archivo Black ship with hive next to Poppins, for the hook,
  the captions and the chat. The word being said can sit on a coloured plate, with a thick
  edge, turned a little, and come in a bit bigger (`captions.plate`, `plate_edge`, `tilt`,
  `pop`). The chat looks like Twitch's (names in colour) or like bubbles with a coloured
  initial, an edge and a hard shadow (`chat.style`); messages come in from below and slide up.
  The banner can rise into place (`intro.motion = "rise"`) and the end card fade in
  (`outro.fade`).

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
