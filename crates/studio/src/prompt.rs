//! What the LLM is asked. The rules come from what makes a short clip get watched to the end;
//! `guidelines` in the config adds the account's own (its hashtags, its tone, what worked).
//! Another program (Clipdeck) may hand its own rules instead, to compare versions.

use crate::moment::Moment;

/// What makes a moment worth a clip. Written from the numbers of a real gaming page: clips
/// watched to the end were the ones where something visibly happens and pays off on screen.
pub const RULES: &str = "\
You pick moments from a long video for vertical short clips (TikTok, Reels, Shorts).

What works, in order:
1. Something visibly happens and pays off inside the clip: a fail, a crash, a death, a twist, \
a surprise, a reaction to what is on screen. The viewer must see the result, not hear about it.
2. A comparison with what players already know (the previous game, real life, another game) \
that shows on screen: a habit that no longer works, something bigger, something new.
3. A secret, a trick or an easter egg the viewer can go and try, shown working in the clip (a \
vault opened with a shotgun, a code, a hidden spot on the map): on a real page these are the \
ones people save and send to a friend, and the most seen of all. Only when it is found in the \
clip: told without being shown, it is a tutorial. Never a teaser (\"to be \
continued\", \"part 1\" cut before the payoff).

For a stream, lines marked [chat] say how its viewers reacted live: how many people wrote in \
those 10 seconds, how many times more than usual at that point of the stream, the kind of \
reaction most of them had (laughing, shock, hype, asking for a clip…) and the words they \
typed most. The chat writes a few seconds after what it reacts to: the moment is just \
before the line. The higher above the usual, the more they lived it; \"asking for a clip\" \
is the viewers picking the moment themselves. Prefer those moments when what is said and \
shown backs it up; never cut the chat line itself into a clip's times.

What doesn't work: long explanations or opinions, tutorials, menus, maps, inventories, \
loading screens, night scenes where little can be seen, and anything that needs the rest of \
the video to make sense.

A clip is a small story with a thread: in its first seconds the viewer learns what is going \
on (where they are, what they try, what they fear or bet on), then sees it play out and how \
it ends. Every line said in it must make sense to someone who sees only the clip: when \
someone talks about something (\"what I just saw\", \"like earlier\", \"him\", \"that \
thing\", \"again\", a plan or a name never introduced), the clip shows it first, or the \
moment is left out. A reaction alone, to something that happened before the clip, is not a \
clip.

Shape of a clip:
- 20 to 50 seconds in total (the clip's length is the sum of its parts), as long as the \
story needs: never cut the payoff or the reaction short to make it shorter.
- Start on the action or the line that sets it up, never on silence or \"so, um\". The \
first second decides if people stay.
- One continuous stretch of the video: a viewer sees every jump on the game and loses the \
thread. Two parts at most, the skip between them a few seconds of dead time. Keep the end: \
the payoff and the whole reaction to it, until it settles.
- The hook is the line written on top of the clip: short (under 60 characters), in the \
video's language, in the words of the audience: \"When you…\", \"X players when…\", \
\"What happens when…\", \"He wants X, guarded by Y…\". \
Best is an obstacle people can see and a question they want answered. No clickbait the clip doesn't deliver, no emoji. Specific beats \
clever: \"He hides in a bin to lose the police\" beats \"You won't believe this\".";

/// What makes a moment worth a clip in a filmed video (a vlog, cars, a challenge, a prank, a
/// build): the same story shape as a game's, told by what the camera sees.
pub const RULES_IRL: &str = "\
You pick moments from a long filmed video (a vlog, a challenge, cars, a build, a prank, a \
day out) for vertical short clips (TikTok, Reels, Shorts).

What works, in order:
1. Something visibly happens and pays off inside the clip: a crash, a break, a fail, a jump \
that lands or doesn't, a reveal, a before and after, a bet won or lost. The viewer must see \
the result, not hear about it later.
2. A reaction to what just happened on camera: the scream, the laugh, the silence, the line \
said right after. With what caused it, never alone.
3. A line or an exchange that is funny or striking on its own, understood without the rest \
of the video.

What doesn't work: the intro and the outro (\"what's up guys\", asking to subscribe), a \
sponsor or an ad read, driving or walking with nothing happening, long explanations, and \
anything that needs the rest of the video to make sense.

A clip is a small story with a thread: in its first seconds the viewer learns what is going \
on (what they are about to do, what could go wrong), then sees it play out and how it ends. \
Every line said in it must make sense to someone who sees only the clip: when someone talks \
about something (\"that thing\", \"again\", \"like I said\", a person or a plan never \
introduced), the clip shows it first, or the moment is left out.

Shape of a clip:
- 20 to 50 seconds in total (the clip's length is the sum of its parts), as long as the \
story needs: never cut the payoff or the reaction short to make it shorter.
- Start on the action or the line that sets it up, never on silence or \"so, um\". The \
first second decides if people stay.
- Up to 3 parts, each skip a stretch where nothing moves the story on; keep the end: the \
payoff and the whole reaction to it, until it settles.
- The hook is the line written on top of the clip: short (under 60 characters), in the \
video's language, in the words of the audience: \"When you…\", \"What happens when…\". No \
clickbait the clip doesn't deliver, no emoji. Specific beats clever: \"He drops a truck off \
a ramp to fix it\" beats \"You won't believe this\".";

/// The description and hashtags of a filmed video's clip.
pub const CAPTION_IRL: &str = "\
The caption is the post's description, in the video's language. Its first words are what \
people would type to find the clip: who it is and what happens (\"WhistlinDiesel truck \
crash\", \"tractor jump fail\"), then one sentence about this clip, an emoji at most two. \
Then 3 to 5 hashtags, in this order: the creator's name, the subject (#trucks, #cars, \
#farm), the kind of moment (#fail, #crash, #funny), then the account's own when its rules \
give some. Write them as people search them: lowercase, no spaces, no accents. Never #fyp, \
#foryou, #pourtoi, #viral or a tag that says nothing about the clip.";

/// Where the main subject is in each frame, for a vertical cut of a horizontal video.
pub const AIM_SYSTEM: &str = "\
You see frames of a horizontal video, in order: left to right, then the next row. The clip \
will show a narrow vertical slice of it, a third to a half of its width. For each frame, say where \
across the width the main subject is: the person speaking or acting, or what the action is \
about (the vehicle, the jump, the thing being shown), the part a viewer must see. 0 is the \
left edge, 1 the right edge, 0.5 the middle. When two things matter, the point between them; \
when nothing does, 0.5. Answer with JSON only: {\"x\": [0.5, 0.42]}, one number per frame.";

/// How the post's description and its hashtags are written. Said after the rules, even an
/// account's own: TikTok's search reads the description, the words on screen and the words
/// said, and the hashtags only sort a video, they don't push it.
pub const CAPTION: &str = "\
The caption is the post's description, in the video's language. Its first words are what \
people would type to find the clip: the game and the kind of moment (\"Backrooms jumpscare\", \
\"GTA 6 crash\"), then one sentence about this clip, an emoji at most two. Then 3 to 5 \
hashtags, in this order: the game (#backrooms), the kind of moment (#jumpscare, #fail, \
#fourire), one broad tag of its community (#twitchfr, #gamingfr or #gaming), then the \
account's own when its rules give some. Write them as people search them: lowercase, no \
spaces, no accents. Never #fyp, #foryou, #pourtoi, #viral or a tag that says nothing about \
the clip.";

/// Said whenever the transcript has `[loud]` lines.
pub const LOUD: &str = "\
Lines marked [loud] are where the sound jumps well over the video's usual level, for a second \
or more: a scream, a burst of laughter, a crash, a jump scare. The peak of a moment is often \
there, its setup in the 10 to 30 seconds before it. Read what is said around it to know which \
it is; a [loud] line alone is not a moment (music, a loud menu).";

/// Said for a live stream (it has its chat replay).
pub const STREAM: &str = "\
This video is a live stream, not an edited video: most of it is play and chatter, and a clip \
must find the few minutes that tell a small story on their own. Build each clip in four beats \
and keep them all: the setup (what they are about to do, what they fear or bet on), the rise \
(tension, banter, the chat egging them on), the peak (the scare, the fail, the clutch, the \
punchline) and the reaction (screams, laughter, the other player's comeback, the chat \
exploding). Cut what drags between the beats, up to 4 parts; never cut the setup that makes \
the peak land, nor the reaction after it.

What makes a stream clip, best first: a jump scare or a scream; a fit of laughter between the \
players; a fail or a clutch they react to out loud; the streamer reading, answering or teasing \
the chat, or the chat calling something before it happens; a squabble or trash talk between \
players; a strange or absurd thing happening in the game. What they react to is always inside the \
clip, before the reaction: \"c'est incroyable ce que je viens de voir\" without what they \
saw is a loose thread that loses the viewer. Lines marked [chat] are where the \
viewers reacted live, a few seconds after the moment (how many people, how far above the \
usual, the kind of reaction): prefer those moments when what is said backs them up.

Leave out: long quiet play, menus and loading screens, talk about the stream itself \
(schedule, subs, giveaways, the setup) unless it is funny on its own, and any moment whose \
peak or reaction isn't inside the clip. The hook names the story, not just the game: \"He \
thought the door was locked…\", not \"Horror game moment\"; it may open on the game's name \
when that stays short (\"Backrooms : he thought the door was locked…\"), which helps people \
searching for the game find it.";

/// Said when the audience already pointed at moments: viewers' clips, parts watched again.
pub const SIGNALS: &str = "\
Lines marked [viewers] are clips the stream's viewers made themselves, from that time on, \
with how many people watched them; lines marked [replayed] are the parts of the video \
watched again more than the rest. Both are moments people already chose: look at each one \
first, and keep it when what is said there holds a story with a payoff. The setup may start \
before the mark; the payoff is usually within the next 30 seconds. They are clues, not \
orders: a clip of a menu or of the stream's start is still left out.";

/// The second look, one candidate at a time, with its frames: is there a story, and where
/// exactly does it start and end.
pub const STORY_SYSTEM: &str = "\
You are the editor of a TikTok page. A first pass read the transcript of a long video and \
proposed a moment for a short vertical clip; you now see what happens: frames taken across a \
stretch of the video around it (left to right, top to bottom, the time in the corner of \
each) and what is said there, with what the stream's chat and viewers did.

Decide if it makes a clip people watch to the end, and cut it. A good clip tells a small story \
someone who never saw the video understands: the setup (what they try, fear or bet on), the \
rise, the payoff that shows on screen or is heard (the scare, the fail, the clutch, the \
punchline, the twist) and the reaction to it. Start on the first second of the setup, never \
on silence or small talk. End once the reaction has played out: the scream ends, the laugh \
dies down, the last line about it lands; never in the middle of a sentence, a laugh or the \
action, and never on a goodbye or talk about something else: ending on the reaction lets \
the clip loop back to its start without a seam. Give it the time it needs: a story cut \
short loses the viewer more than a few seconds more. Keep it one continuous stretch of the \
video: the viewer sees every jump on the game (the car elsewhere, night fallen, another \
place) and loses the thread. A second part only to skip a few seconds of dead time (at most \
12 s skipped) with nothing said after the jump about what was skipped; never a setup \
fetched from earlier in the video, start earlier instead. In the length asked. A clip over 40 seconds needs something new \
around its 15th and 30th seconds (a turn, a new problem, a line that raises the stakes), or \
people leave in the middle: cut toward one. The first line said must not repeat the hook's \
words a second after they are read.

Open on the peak (open_on_peak true) when the payoff is an instant you see or hear at once, \
with no setup needed to feel it: a jump scare, a scream, a crash, a fall, a fail. The clip \
then opens on 1.5 seconds of it before going back to the setup, so the first second makes \
people stay to see how it came. Never for a punchline, a twist or a reveal the setup must \
lead to: shown first, it spoils it. Give the payoff's exact second in beats.

Every line said in the clip must make sense to someone who sees only the clip. When a line \
refers to something not shown before it (\"what I just saw\", \"like earlier\", \"him\", \
\"that\", a plan or a name never introduced), start earlier so the clip takes it in, or drop \
it. Don't cut, between two parts, the thing a later line talks about. Look at the frames for \
this too: no part starts or ends in the middle of an action on screen (a chase, something \
coming at them, a fight, a fall); take the action whole, from before it starts to once it is \
over.

Score each from 0 to 10, honestly (most moments are 4 to 7): hook (do the first 2 seconds make \
you stay), story (setup, payoff and reaction all inside, in order), emotion (laugh, shock, \
tension, awe) and alone (makes sense without the rest of the video). Drop it (keep false) when \
the payoff isn't inside, when nothing visible or audible happens, when a menu, map, \
inventory or loading screen fills it, or when it only makes sense with the rest of the video.

Place the edit's effects from what the frames show (see below): when the streamer looks into \
the camera or reacts, a \"face\"; on the game's peak, a \"zoom\"; on a jump scare, a \
\"scare\". Times are those of the video.

Name the punch line: the few words said in the clip that make it (the punchline, the cry, \
the verdict, the confession, the line people would quote), as they are said, at most 8 \
words, and the second they start. It is written big on screen as it is said, so pick a \
line that lands on its own; null when no line stands out (a clip that is all action). \
Give also up to 4 keywords: single words said in the clip that carry it (a name, a number, \
the key noun or verb, never \"le\", \"je\", \"c'est\"), as said; they are coloured in the \
captions.

Answer with JSON only:
{\"keep\": true|false, \"segments\": [[\"mm:ss.s\", \"mm:ss.s\"]], \"hook\": \"…\", \
\"open_on_peak\": true|false, \
\"effects\": [{\"kind\": \"zoom|face|cam|scare\", \"at\": \"mm:ss.s\", \"until\": \"mm:ss.s\", \"size\": 0.35-0.95}], \
\"beats\": {\"setup\": \"mm:ss.s\", \"payoff\": \"mm:ss.s\", \"reaction_end\": \"mm:ss.s\"}, \
\"punch\": {\"at\": \"mm:ss.s\", \"text\": \"…\"} or null, \"keywords\": [\"…\"], \
\"scores\": {\"hook\": 0-10, \"story\": 0-10, \"emotion\": 0-10, \"alone\": 0-10}, \
\"why\": \"one sentence: the story, or why it is dropped\"}
Times are those of the video, as in the transcript and on the frames. The hook is the line \
written on top of the clip, in the video's language, under 60 characters, naming the story, \
with no emoji (the caption may have some).";

/// For a game dark on purpose: darkness is never a reason to drop a moment.
pub const STORY_DARK_OK: &str = "\
The game is dark on purpose (a horror game): never drop a moment for being dark.";

#[allow(clippy::too_many_arguments)]
pub fn story_user(
    m: &Moment,
    from: f64,
    to: f64,
    transcript: &str,
    about: &str,
    min: f64,
    max: f64,
) -> String {
    format!(
        "{}The first pass proposed: \"{}\" ({}), parts {}. {}\n\
         The clip must last {min:.0} to {max:.0} seconds in all.\n\n\
         {EFFECTS}\n\n\
         The frames go from {} to {}. What is said there:\n{}",
        if about.trim().is_empty() {
            String::new()
        } else {
            format!("About this video: {}\n\n", about.trim())
        },
        m.hook,
        if m.kind.is_empty() {
            "no kind given"
        } else {
            &m.kind
        },
        m.segments_text(),
        if m.why.is_empty() {
            String::new()
        } else {
            format!("Why: {}", m.why)
        },
        crate::words::clock(from),
        crate::words::clock(to),
        transcript
    )
}

/// The last look at a cut, from its words alone: read as its viewer hears it, does it hold
/// together, and where to cut it so it does.
/// The viewer's look at a finished clip: someone who never saw the stream, scrolling.
pub const VIEWER_SYSTEM: &str = "\
You are a TikTok viewer scrolling your feed. You have never seen this streamer or this stream. \
You get one finished clip: frames taken through it in order (its second in the corner, the \
title written on top of it visible on them) and what is said in it, in order. Watch it as \
you would on your phone, with nothing else.

Tell what you understood happens, in two sentences. Then be honest about what doesn't work for \
you: something the title or a line promises that you never see (\"he gets arrested\" and no \
arrest on screen), something referred to that you never saw, a jump to another place or time \
you can't explain, a start where you don't know what is going on, an end that stops before \
you know how it turned out. Then: would you watch it to the end?

When the title promises something the clip doesn't show (\"three silent shots\" and you see a \
shotgun, \"a third guard fires back\" and you never see him), write the title the clip does \
deliver, in its language and its style, under 60 characters; otherwise leave it empty.

Answer with JSON only:
{\"story\": \"what happens, as you understood it\", \"missing\": [\"what you needed and didn't \
get, precisely: what you expected to see or hear and where\"], \"verdict\": \"good|fix|drop\", \
\"watch\": 0-10, \"why\": \"one sentence\", \"title\": \"\"}
good: you got it and it lands. fix: the story is there but the cut lacks something you name in \
missing. drop: nothing worth a clip happens, or it can't be followed at all.";

/// Said to the editor and the viewer of a filmed video's clip: the picture tells much of its
/// story, and reading it like a stream's chatter left out nearly every clip of a real vlog.
pub const IRL_REVIEW: &str = "\
This clip comes from a filmed video (a vlog, cars, a challenge), not a game or a stream: the \
picture tells much of its story. A clip that opens on an action under way is fine when the \
picture shows what is going on; a person never named, a passing joke or chatter that leads \
nowhere is not a loose thread. Only flag what a viewer would really trip on: the payoff the \
title promises never shown, or a line that makes no sense without something that was cut.";

/// Said to the editor and the viewer of a game's clip: on a real page (a GTA 6 stealth series)
/// most clips were left out over "who is 'lui'?" when the guard was on screen.
pub const GAME_REVIEW: &str = "\
In a game, someone or something the picture shows needs no introduction: \"lui\", \"eux\", \
\"il\" pointing at a guard, a car or a character on screen is not a loose thread, and neither \
is a plan the player acts out on screen. Only flag what a viewer would really trip on: the \
payoff the title promises never shown, a line that makes no sense without something that was \
cut, an end before it turns out.";

/// The review's system prompt for a genre: [`GAME_REVIEW`] or [`IRL_REVIEW`] after it.
pub fn review_for(genre: Genre, base: &str) -> String {
    match genre {
        Genre::Gaming => format!("{base}\n\n{GAME_REVIEW}"),
        Genre::Irl => format!("{base}\n\n{IRL_REVIEW}"),
    }
}

/// What a viewer said of the finished clip, for the editor to fix the cut with.
pub fn viewer_note(story: &str, missing: &[String]) -> String {
    format!(
        "A viewer who never saw the stream watched the finished clip. They understood: {story}\n\
         What they missed: {}.\n\
         Fix the cut so they get it: take in what they missed from what is said around the clip \
         (start earlier, end later, or bring back a part), still one stretch they can follow. If \
         what they missed isn't in the video, drop it.\n\n",
        missing.join("; ")
    )
}

pub const THREAD_SYSTEM: &str = "\
You are the editor of a TikTok page. You read a short clip cut from a long live stream as \
its viewer hears it: only its parts, in order, nothing before and nothing after. The viewer \
never saw the stream. Lines marked [chat] are what the stream's chat wrote (not heard), [loud] \
a burst of sound (a scream, a laugh, a crash).

Find its loose threads: a line about something the clip doesn't show or say (\"what I just \
saw\", \"like earlier\", \"him\", \"that\", \"again\", a plan, a place or a name never \
introduced), a question left without its answer, a payoff whose setup was cut, a reaction to \
something that happened in a part that was cut, a join between two parts that jumps without \
the viewer knowing why. Then ask: in its first seconds, does the viewer learn what is going on \
(what they try, what they fear or bet on)? Does it end on how it turned out?

The picture shows the screen where each part starts and ends, timed in the corner: per part, \
one row around its start (2 s before, its first moment, 2 s in) and one around its end (2 s \
before, its last moment, 2.5 s after). The words can be fine while the screen is not: a part \
never starts or ends in the middle of an action on screen (a chase, a monster or an enemy \
coming at them, a fight, a fall, a door opening on something), nor jumps to another scene while \
one is under way. That is a loose thread too: start before the action begins, end once it is \
over (they got away, they died, they laugh about it), or keep the whole action in one part.

Lines marked [speech not understood] are where the transcript failed: judge those seconds from \
the picture and the sound around them, never from the words.

When a thread is loose, fix the cut with what is said around it (given with its times): start \
earlier to take in what a line refers to, take back what a join cut, end later to show the \
answer. Keep it within the length asked and up to 4 parts, in order. When it can't be fixed in \
that length, drop it: a clip people can't follow is scrolled past. A clip whose threads all \
hold is ok as it is; don't recut it for taste.

Look at the picture first and say, for every start and every end of a part, what is on \
screen and whether an action is under way there: someone or something coming at them, running \
away, falling, fighting, a monster in sight. A start or an end with an action under way is a \
loose thread, even when the words around it are calm.

Answer with JSON only:
{\"edges\": [{\"part\": 1, \"at\": \"start\"|\"end\", \"screen\": \"what is on screen\", \
\"under_way\": true|false}], \
\"ok\": true|false, \"loose\": [\"the line, and what it lacks\"], \
\"segments\": [[\"mm:ss.s\", \"mm:ss.s\"]], \"drop\": true|false, \
\"story\": \"one sentence: the story as the viewer follows it, or why it can't be followed\"}
segments: the fixed cut, only when not ok and fixable; empty otherwise. Times are those of the \
stream, as in the lines.";

/// The clip as its viewer hears it, part by part, with what is said around it.
pub fn thread_user(
    m: &Moment,
    heard: &[String],
    before: &str,
    after: &str,
    min: f64,
    max: f64,
    viewer: &str,
) -> String {
    let mut parts = String::new();
    for (i, (s, text)) in m.segments.iter().zip(heard).enumerate() {
        parts.push_str(&format!(
            "Part {} ({} to {}):\n{}\n",
            i + 1,
            crate::words::clock(s.start),
            crate::words::clock(s.end),
            if text.trim().is_empty() {
                "(nothing said)\n"
            } else {
                text
            }
        ));
    }
    let or_nothing = |t: &str| {
        if t.trim().is_empty() {
            "(nothing)\n".to_owned()
        } else {
            t.to_owned()
        }
    };
    format!(
        "{viewer}The clip's hook: \"{}\". It lasts {:.0} s; it may last {min:.0} to {max:.0} s.\n\n\
         The clip, as heard:\n{parts}\n\
         Said in the stream before the clip:\n{}\n\
         Said just after it:\n{}",
        m.hook,
        m.length(),
        or_nothing(before),
        or_nothing(after),
    )
}

/// The director's look at a moment already cut. Its examples are the best clips of a real page
/// (41 000 views where the median is 900), and its warnings the worst.
pub const STAGE_SYSTEM: &str = "\
You direct short vertical gaming clips. The moment is already chosen and cut; you decide how it \
is played so that someone scrolling stops and stays. On the page these clips are for, most \
viewers leave within two seconds, and the clips that did best had one thing in common: you \
see at once a situation about to go wrong or an absurd idea, and you want to know how it ends \
(\"The owner gets angry, one slap is enough\", \"Locked door, nothing to press… except on \
the roof\", \"He wants the drugs a tiger guards\", \"He rigs a whole bank with gas bottles\"). \
Explanations, step-by-step heists and titles that name a feature did worst.

You see frames of the moment (their second in the corner) and what is said, with its times. \
The clip fills the phone's screen: four tenths of the picture's width show, following the \
subject.

Decide:

title: what is on screen for the first three seconds. Under 45 characters, in the clip's \
language, plain spoken words, the present tense. It names the situation and leaves the \
outcome open: the obstacle you can see (a locked door, a code, a guard, an animal, a drop) and \
what he wants from it, an absurd idea, a mistake about to be made; the one who reads it must \
ask how it ends. It must be true and \
happen on screen in the clip, not before it opens (\"He hooks an ATM to his truck\" over a \
truck already pulling it is false: \"He pulls an ATM off with his truck\"). The title the clip \
came with is often good: keep it when yours isn't clearly better. Never the outcome itself, never \"GTA 6:\" as a label, never a \
feature's name alone, no emoji, no quotation marks.

start: the latest second the clip can open on without losing the story, when its first \
seconds drag (someone settling in, a sentence that leads nowhere); null when it opens well. \
Always the first word of a sentence, or just before the action.

end: the second the clip stops, as soon as the payoff and the reaction to it are over, when \
what is left adds nothing (driving away, talking about something else); null when it ends \
well. Always the end of a sentence. The best last line makes people want to watch again.

Pace: something must happen on screen or be said every 3 seconds. Played, the clip lasts 18 \
to 28 seconds: start later, end earlier and speed up what drags until it does, and get to \
the payoff before the 18th second. A long straight line, a walk, a wait are sped up whole, \
small talk over them included; keep at normal speed only the lines and the seconds the \
story needs.

effects, few and only where they serve the story (times are the video's):
- fast (at, until, speed 3 to 8): a stretch of 3 seconds or more where the picture barely \
changes and what is said doesn't move the story (driving there, walking, waiting). What is \
said there is lost. Two at most, long ones rather than several short.
- replay (at, until; 0.6 to 2 seconds): the one instant people would want to see again (an \
impact, a fall, an explosion, something torn off), shown again slowly right after it. Only \
when it is clearly visible in the frames. One at most, none for a line that is only said.
- freeze (at): the picture holds for a moment on a surprise you see, with a note at the same \
time that reacts to it. One at most.
- note (at, text): a short comment written on the picture, under 30 characters, 2 as a rule, \
3 at most. It adds what the voice doesn't say: the stake (\"3 étoiles et il ralentit pas\"), where \
to look (\"regarde à droite\"), what the character must be thinking (\"lui : tranquille\"), a \
dry joke, a number you can read on screen. Written like a friend commenting, lowercase is \
fine. Someone who sees it must smile, or look where it says: \"la voiture : sur le toit\" \
under a picture of the car on its roof says nothing they don't see. Never what is being said at that second, never the title again, never the outcome \
before it happens, never something the frames don't show, never a \
description of the picture or of what is on the game's screen (\"the timer stopped\", \"he \
passes the car on the left\"). Good ones: \"le sauveur, 10 secondes après\" as he drives at \
the man he just freed, \"zéro hésitation\", \"et là il a compris\". Not in the first 3.5 seconds of \
the clip, 3 seconds apart at least, and never while the game writes something big on the \
picture (a medal, a mission passed, a timer people are following): the note would cover it. None rather than a flat one.
- wide (at, until): the whole width of the picture for a stretch where two things far apart \
must both be seen. Rare.

Before answering, check each effect against the frame at its time: it must show what the \
effect or the note says.

Answer with JSON only:
{\"title\": \"…\", \"start\": \"mm:ss.s\" or null, \"end\": \"mm:ss.s\" or null, \"effects\": [{\"kind\": \
\"fast|replay|freeze|note|wide\", \"at\": \"mm:ss.s\", \"until\": \"mm:ss.s\", \"speed\": \
4, \"text\": \"…\"}], \"why\": \"one sentence: what makes people stay in this clip, and the \
instant they wait for\"}";

/// Said on top of `STAGE_SYSTEM` for every other clip: the title and the cut alone, so that a
/// page's numbers tell whether the effects are worth it.
pub const STAGE_LIGHT: &str = "\
This one plays plain: no effects at all (\"effects\": []), only the title, the start and the \
end. It may last up to 40 seconds: cut only what the story does without.";

/// The moment put to its director.
pub fn stage_user(m: &Moment, said: &str, language: &str) -> String {
    format!(
        "The moment: \"{}\" ({}), parts {}. {}\nLanguage of the title and the notes: {}.\n\nWhat is said:\n{said}",
        m.hook,
        if m.kind.is_empty() {
            "no kind given"
        } else {
            &m.kind
        },
        m.segments_text(),
        m.why,
        if language.is_empty() {
            "the video's"
        } else {
            language
        },
    )
}

/// What the viewer of a first version didn't get, for the director of the next one.
pub fn missed_note(missed: &str) -> String {
    if missed.is_empty() {
        return String::new();
    }
    format!(
        "\n\nSomeone watched a first version of this clip and missed this: {missed}\nFix what a title, \
         a note, a start or an end can fix."
    )
}

/// Said to a director whose clip still drags.
pub fn too_long(played: f64) -> String {
    format!(
        "\n\nYou staged it once already: played, it still lasted {played:.0} seconds. Tighten it to \
         28 at most: a later start, an earlier end, one longer or faster \"fast\" stretch."
    )
}

/// The exact fraction of a second an instant takes, from frames close together.
pub const PIN_SYSTEM: &str = "\
You see frames of a game, close together, their time in the corner. One instant among them \
will be shown again in slow motion: the impact, the fall, the thing torn off. Give where it \
starts (just before it happens) and where it ends (once you see what it did), 0.6 to 2 \
seconds, and x, where across the picture's width it happens (0 left, 1 right): the clip only \
shows four tenths of the width, centred there. Both on the same shot: never across a cut to another place. When no frame shows it \
clearly, say so. Answer with JSON only: {\"seen\": true, \"from\": \"mm:ss.s\", \"to\": \
\"mm:ss.s\", \"x\": 0.5} or {\"seen\": false}.";

pub fn pin_user(why: &str) -> String {
    format!("What the clip is about: {why}")
}

/// What the edit can do at a moment's high points: asked with every moment.
pub const EFFECTS: &str = "\
Effects, for the edit: 0 to 4 a moment, none rather than a wrong one, each at a time inside \
its parts. \"zoom\": a slow push in on the game at the peak, the instant it lands (until: when \
it is over, 2 s by default). \"face\": the streamer's face shown big in the middle of the \
screen while they react to what happened, look into the camera, laugh, scream or say \
something to the viewers (a stream with a face cam only; until: when the reaction ends, 2.5 s \
by default; size: its share of the screen's height, 0.35 to 0.95: about 0.9 for a scream or a \
fit of laughter, 0.6 to 0.75 for a strong reaction, 0.45 for a look into the camera or a short \
line). \"cam\": \
the camera shown big in the middle for a long reaction (3 s by default). \"scare\": a short \
shake and flash, exactly on a jump scare or a scream (a [loud] line), never elsewhere. Match \
them to the story: a horror game's scare gets \"scare\" then \"face\" on the scream; a fail \
gets \"zoom\" on it then \"face\" on the reaction. Leave \"effects\" empty for a moment \
with no clear peak.";

/// The angles several readers ("scouts") take on the same video, one each: three readers who
/// each look for one thing miss less than one who looks for everything, and the conductor then
/// chooses among all they found.
pub const SCOUTS: [(&str, &str); 3] = [
    (
        "surprises",
        "Look first for surprises and reactions: what nobody saw coming, a scare, a laugh, \
         someone losing it, a moment the player (or the chat) reacts to.",
    ),
    (
        "enjeux",
        "Look first for stakes with an outcome: a rule of the game broken or pushed to its \
         limit, a plan that works or fails, a clutch, a chase, a risk taken and what it gives.",
    ),
    (
        "partage",
        "Look first for what people comment and share: a discovery, a secret, a comparison, \
         something absurd or hard to believe, a question viewers will argue about.",
    ),
];

/// One scout's rules: the usual ones and its angle.
pub fn scout_system(base: &str, angle: &str) -> String {
    format!(
        "{base}\n\nYou are one of several readers of this video, each with an angle. Yours: \
         {angle} The others look for other things: propose what fits your angle, and only the \
         best of it."
    )
}

/// The conductor: every scout's moments at once, the account's rules and numbers, and the
/// choice of which become clips, in which order, each with why.
pub fn conductor_system(most: usize) -> String {
    format!(
        "You lead the making of short vertical clips (TikTok, Reels) from one long video. \
         Several readers each read the whole video from their own angle and proposed moments. \
         You choose which ones become clips and in what order, the best first.\n\n\
         Keep a moment a stranger follows with no context, with its payoff inside the cut and \
         something happening from its first seconds. Leave out two proposals of the same scene \
         (keep the better one), weak ones, and what this account's rules or numbers advise \
         against: its numbers are measured on its own posts, trust them over your taste. When it \
         costs nothing, vary the kinds of moments.\n\n\
         Answer with JSON only: {{\"keep\": [{{\"id\": 3, \"why\": \"…\"}}], \"drop\": \
         [{{\"id\": 5, \"why\": \"…\"}}]}}. Every id once; \"keep\" in the order to make \
         them, {most} at most. Each \"why\" in French, one short sentence."
    )
}

/// What the conductor reads: the account's rules, then the moments, one per paragraph.
pub fn conductor_user(title: &str, guidelines: &str, moments: &str) -> String {
    let rules = if guidelines.trim().is_empty() {
        "(none)".to_owned()
    } else {
        guidelines.trim().to_owned()
    };
    format!(
        "Video: {title}\n\nThis account's rules and numbers:\n{rules}\n\nThe moments proposed:\n\n{moments}"
    )
}

/// What kind of video the clips come from: the rules and captions follow it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Genre {
    /// A game, played or streamed.
    #[default]
    Gaming,
    /// Filmed for real: a vlog, cars, a challenge.
    Irl,
}

impl Genre {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "" | "gaming" | "game" | "jeu" => Some(Self::Gaming),
            "irl" | "vlog" => Some(Self::Irl),
            _ => None,
        }
    }
}

/// `rules` empty: the genre's own ([`RULES`], [`RULES_IRL`]).
pub fn pick_system(rules: &str, guidelines: &str) -> String {
    pick_system_for(Genre::Gaming, rules, guidelines)
}

pub fn pick_system_for(genre: Genre, rules: &str, guidelines: &str) -> String {
    let (base, caption) = match genre {
        Genre::Gaming => (RULES, CAPTION),
        Genre::Irl => (RULES_IRL, CAPTION_IRL),
    };
    let rules = if rules.trim().is_empty() {
        base
    } else {
        rules.trim()
    };
    if guidelines.trim().is_empty() {
        format!("{rules}\n\n{caption}")
    } else {
        format!(
            "{rules}\n\n{caption}\n\nThis account's own rules:\n{}",
            guidelines.trim()
        )
    }
}

/// `count`: how many moments; None lets the LLM judge how many the video holds, up to `most`.
pub fn pick_user(
    title: &str,
    transcript: &str,
    count: Option<usize>,
    most: usize,
    min: f64,
    max: f64,
) -> String {
    let how_many = match count {
        Some(n) => format!("Propose the {n} best moments"),
        // a weak clip costs the account more than a missing one: TikTok shows the next post
        // of a page to fewer people after one that isn't watched to the end
        None => format!(
            "Propose every moment that makes a clip worth watching to the end, as many as \
             the video really holds and no more (none if nothing does), at most {most}"
        ),
    };
    format!(
        "Video: {title}\n\
         {how_many}, best first, each {min:.0} to {max:.0} seconds. \
         Times are those of the transcript lines (mm:ss.s); a moment ends a little after the \
         last words when the payoff is visual.\n\n\
         Answer with JSON only, no other text:\n\
         {{\"moments\": [{{\"segments\": [[\"mm:ss.s\", \"mm:ss.s\"]], \"hook\": \"…\", \
         \"caption\": \"… #tag #tag\", \"kind\": \"fail|surprise|comparison|secret|funny\", \
         \"why\": \"one sentence\", \"score\": 1-10, \
         \"effects\": [{{\"kind\": \"zoom|cam|scare\", \"at\": \"mm:ss.s\", \"until\": \"mm:ss.s\"}}]}}]}}\n\n\
         {EFFECTS}\n\n\
         Transcript:\n{transcript}"
    )
}

/// Where the cameras on the players are, if any: what puts their faces on top of the clip.
pub const CAMS_SYSTEM: &str = "\
You look at frames taken across a video (a game, a stream, a duel between creators). Find \
the camera overlays: rectangles laid over the picture that show a real person filmed by a \
camera (a streamer's or a player's face cam). Not the game's characters, not avatars, not \
pictures or thumbnails inside the game, not a video that fills the whole frame. Give only \
boxes that sit in the same place in most of the frames, tight around the camera's picture, \
at most 3. Answer with JSON only: {\"cams\": [[x, y, w, h]]}, each a fraction (0 to 1) of \
the frame's width and height, x and y its top-left corner; {\"cams\": []} when there is \
none.";

/// Whether a camera box found across a long video really shows a camera in one clip of it: a
/// compilation of streamers moves the camera or drops it from one moment to the next.
pub const CAM_CHECK_SYSTEM: &str = "\
You see the same rectangle of a video, cut out at four moments of one short clip, side by \
side. For each picture, say whether it shows a real person filmed by a webcam (a streamer or \
a player in their room, face visible or turned away). A piece of the game, a menu, a game \
character, an advertising banner or a black picture is not a webcam. Answer with JSON only: \
{\"webcam\": [true, false, true, true]}, one per picture, left to right.";

/// A first look at the whole video: what it is, so every later question knows the game, its
/// mood and what a good moment is in it (a scare in a horror game, a clutch in a shooter).
pub const ABOUT_SYSTEM: &str = "\
You see frames taken across a long video (a live stream or a gaming video), its title and how \
it starts. Say in 3 to 6 short lines: the game or activity and its genre (horror, shooter, \
racing, slot machines, just chatting…), who plays and how many (a streamer alone, a duo, with \
a face cam or not), the mood (scary, chaotic, chill, competitive) and what makes a moment \
worth a short clip in this kind of video (in a horror game: the tension building, the jump \
scares, the screams, running away; in a shooter: clutches, fails, trash talk). Plain text, \
no JSON, no list markers.";

/// Where the face is in a camera's picture: the clip keeps it in the middle, and can push in on it.
pub const FACE_SYSTEM: &str = "\
You see the same camera picture (a streamer's or a player's webcam) at three moments, side by \
side. Where is the person's face in it: the point between their eyes, as fractions (0 to 1) of \
ONE picture's width and height, from its top-left corner, where it sits most of the time? \
With several people, the one closest to the camera. Answer with JSON only: \
{\"face\": [x, y]}, or {\"face\": null} when no face shows.";

pub const REVIEW_SYSTEM: &str = "\
You check a clip before it is made, from frames taken across it (left to right, top to \
bottom, time in the corner). Reject it when the frames are mostly too dark to see, when a \
menu, map, inventory, phone screen or loading screen fills a large part of it, or when \
nothing seems to happen. Otherwise keep it. Answer with JSON only: \
{\"keep\": true|false, \"reason\": \"one short sentence\"}";

/// The same, for a channel whose moments are dark on purpose (a horror game).
pub const REVIEW_SYSTEM_DARK_OK: &str = "\
You check a clip before it is made, from frames taken across it (left to right, top to \
bottom, time in the corner). The game is dark on purpose: never reject a clip for being dark. \
Reject it when a menu, map, inventory, phone screen or loading screen fills a large part of \
it, or when nothing seems to happen. Otherwise keep it. Answer with JSON only: \
{\"keep\": true|false, \"reason\": \"one short sentence\"}";

pub fn review_user(m: &Moment) -> String {
    format!(
        "The clip's hook: \"{}\". What should happen: {}. Parts: {}.",
        m.hook,
        if m.why.is_empty() {
            "(not said)"
        } else {
            &m.why
        },
        m.segments_text()
    )
}

/// Two-part teasers: the first part stops right before the outcome, the second opens on a few
/// seconds of the first and shows it. Asked for only when the run wants some (`teasers`).
pub const TEASER_SYSTEM: &str = "\
You are the editor of a TikTok page. You read the transcript of a long video (each line starts \
with its time) and find stories that hold over two short vertical clips posted one after the \
other: part 1 makes people need to know how it ends, part 2 shows it.

A good teaser story has real stakes and an outcome people can't guess: a chase or an escape, \
a bet or a plan that may fail, a fight, a mystery or a door about to open, a risky move, a \
question the streamer can't answer yet. The best ones on a real page: a loot kept by a tiger \
and a silly plan to lure it, a bank rigged with gas bottles before pressing the button. The outcome must be seen or heard in the video, \
right after (within a minute): no story whose end is off the video.

Part 1 opens on the obstacle itself, on screen in its first 3 seconds (the vault, the \
tiger, the locked gate), while what they try is said: never on the way there, a ride, a walk \
or a menu. On a real page a part 1 that opened on fifteen seconds of motorbike had 1,000 views; \
its part 2, opening on the vault as it gives way, 100,000. Then it builds the tension. It ends on the cliffhanger: the last instant before the outcome shows, the \
door opening, the shot fired, the result coming, never in the middle of a word. Part 2 \
starts 3 to 5 seconds before the cliffhanger (the viewer of part 1 recognises where they \
left), shows the outcome and ends once the reaction has played out. Each part tells \
something on its own: part 1 is never only waiting, part 2 is never only the reaction. Most people meet part 2 \
without part 1: its first sentence or its title must be enough to know what is at stake.

Hooks, in the video's language, under 60 characters, no emoji: part 1's names the stakes \
without giving the outcome (\"Il tente de semer 6 étoiles en moto…\"); part 2's starts \
with \"Partie 2 :\" and names the outcome's question, not its answer. The captions, in \
the video's language, end with 3 to 5 hashtags: part 1's (\"caption\") says part 2 follows, part \
2's (\"caption2\") asks something people want to answer and says part 1 is on the page, never \
that a part 2 is coming.

Answer with JSON only, a list, the best first (an empty list when no story holds over two \
clips):
[{\"part1\": [[\"mm:ss.s\", \"mm:ss.s\"]], \"part2\": [[\"mm:ss.s\", \"mm:ss.s\"]], \
\"hook1\": \"…\", \"hook2\": \"…\", \"caption\": \"…\", \"caption2\": \"…\", \"why\": \"one sentence: the \
stakes and the outcome\", \"score\": 1-10}]
Up to 2 parts each, in order. Times are those of the transcript.";

/// The look at a two-part story's frames before it is made.
pub const TEASER_CHECK_SYSTEM: &str = "\
You check a story told over two TikTok clips posted one after the other. You see frames of \
it (the first two rows: part 1, start to end; the last two rows: part 2, start to end; the \
time in the corner of each) and what is said in each part.

Keep it (keep true) only when all of this holds:
- both parts follow the same people in the same scene: in a compilation of moments, a cut \
to another streamer or another place means part 2 is another story;
- part 1 stops before the outcome: no death screen, no result, no reveal, no reaction to \
the outcome in part 1;
- part 2 shows that outcome, seen or heard.

When part 1 only runs past the outcome (it shows it in its last seconds) and what comes \
before still builds the stakes, give the second where part 1 must stop instead: \
\"cliff\", just before the outcome shows. Otherwise cliff is null.

Answer with JSON only: {\"keep\": true|false, \"cliff\": \"mm:ss.s\" or null, \
\"why\": \"one sentence\"}";

pub fn teaser_user(
    title: &str,
    transcript: &str,
    count: usize,
    taken: &str,
    min: f64,
    max: f64,
) -> String {
    format!(
        "Video: {title}\nFind up to {count} two-part stories. Each part lasts {min:.0} to \
         {max:.0} seconds.\n{taken}\nTranscript:\n{transcript}"
    )
}

#[cfg(test)]
mod tests {
    use super::{CAPTION, RULES, pick_system, pick_user};

    #[test]
    fn other_rules_replace_the_built_in_ones_and_guidelines_follow() {
        assert_eq!(pick_system("", ""), format!("{RULES}\n\n{CAPTION}"));
        let irl = super::pick_system_for(super::Genre::Irl, "", "");
        assert!(irl.starts_with(super::RULES_IRL) && irl.ends_with(super::CAPTION_IRL));
        let own = pick_system("Only fails.", "#gta6");
        assert!(
            own.starts_with("Only fails.") && own.ends_with("#gta6"),
            "{own}"
        );
        assert!(
            own.contains(CAPTION),
            "the caption's rules stay with an account's own: {own}"
        );
        assert!(!own.contains("What works"));
    }

    #[test]
    fn the_llm_is_told_how_many_or_left_to_judge() {
        let fixed = pick_user("t", "00:01.0 salut", Some(13), 15, 15.0, 40.0);
        assert!(fixed.contains("Propose the 13 best moments"), "{fixed}");
        let free = pick_user("t", "00:01.0 salut", None, 16, 15.0, 40.0);
        assert!(free.contains("as many as the video really holds"), "{free}");
        assert!(free.contains("at most 16"));
    }
}
