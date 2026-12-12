//! Captions: WebVTT (or SRT, which reads the same here) into cues, what's on screen at a moment, and how big and in
//! what ink and box the profile has them (each app draws them itself).

/// One caption: from `start` to `end` (seconds), its words with the styling tags taken off (the apps draw their own),
/// and where on the picture it goes when its file says (an anime dub's signs, as Crunchyroll placed them).
#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub start: f64,
    pub end: f64,
    pub text: String,
    pub place: Option<Place>,
}

/// Where a caption goes, as fractions of the picture: the point (`x`, `y`), and which of its box's edges sits there:
/// `across` 0 its left, 0.5 its middle, 1 its right; `down` 0 its top, 0.5 its middle, 1 its foot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub across: f32,
    pub down: f32,
}

/// A caption on screen where its file placed it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sign {
    pub text: String,
    pub place: Place,
}

/// A cue's place from its WebVTT settings ("position:47.5%,center line:9.4%,end align:center"); None unless its line
/// is a percentage of the picture (a line number is the foot's, as any caption's).
fn place(settings: &[&str]) -> Option<Place> {
    let share = |v: &str| v.strip_suffix('%')?.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| (v / 100.).clamp(0., 1.));
    let (mut x, mut across, mut y, mut down, mut align) = (None, None, None, 0., 0.5);
    for setting in settings {
        let Some((name, value)) = setting.split_once(':') else { continue };
        let (value, edge) = value.split_once(',').unwrap_or((value, ""));
        match name {
            "position" => {
                x = share(value);
                across = match edge {
                    "line-left" => Some(0.),
                    "center" => Some(0.5),
                    "line-right" => Some(1.),
                    _ => None,
                };
            }
            "line" => {
                y = share(value);
                down = match edge {
                    "center" => 0.5,
                    "end" => 1.,
                    _ => 0.,
                };
            }
            "align" => {
                align = match value {
                    "left" | "start" => 0.,
                    "right" | "end" => 1.,
                    _ => 0.5,
                }
            }
            _ => {}
        }
    }
    Some(Place { x: x.unwrap_or(align), y: y?, across: across.unwrap_or(align), down })
}

/// "01:02:03.456", "02:03,456" or "3.5" in seconds; None when it isn't a time (the cue is skipped, not put at 0).
fn stamp(value: &str) -> Option<f64> {
    value.split(':').try_fold(0., |total, part| Some(total * 60. + part.replace(',', ".").parse::<f64>().ok()?))
}

/// The cues in `text`, by start. A cue with a time that can't be read, no words, or that doesn't end after it starts
/// is left out.
pub fn parse(text: &str) -> Vec<Cue> {
    let text = text.replace('\r', "");
    let mut cues: Vec<Cue> = text
        .split("\n\n")
        .filter_map(|block| {
            let mut lines = block.lines();
            let (a, b) = lines.find_map(|line| line.split_once("-->"))?;
            let start = stamp(a.trim())?;
            let mut after = b.split_whitespace();
            let end = stamp(after.next()?)?;
            let place = place(&after.collect::<Vec<_>>());
            let mut inside = false;
            let words: String = lines
                .collect::<Vec<_>>()
                .join("\n")
                .chars()
                .filter(|c| match c {
                    '<' => {
                        inside = true;
                        false
                    }
                    '>' if inside => {
                        inside = false;
                        false
                    }
                    _ => !inside,
                })
                .collect::<String>();
            let words = ass_marks(&words).trim().to_string();
            (!words.is_empty() && start.is_finite() && end.is_finite() && end > start).then_some(Cue {
                start,
                end,
                text: words,
                place,
            })
        })
        .collect();
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    cues
}

/// What a file made from .ass subtitles (an anime's signs) left in its words, done as .ass means it: \h a hard
/// space, \N a new line, \n a space; its {\...} styling taken off, as the WebVTT tags are.
fn ass_marks(words: &str) -> String {
    if !words.contains('\\') {
        return words.to_string();
    }
    let mut out = String::with_capacity(words.len());
    let mut chars = words.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('{', Some('\\')) => {
                for c in chars.by_ref() {
                    if c == '}' {
                        break;
                    }
                }
            }
            ('\\', Some('h')) => {
                chars.next();
                out.push('\u{a0}');
            }
            ('\\', Some('N')) => {
                chars.next();
                out.push('\n');
            }
            ('\\', Some('n')) => {
                chars.next();
                out.push(' ');
            }
            _ => out.push(c),
        }
    }
    out
}

/// Most cues on screen at once; past [`LINES`], the short ones share a line.
const AT_ONCE: usize = 8;
const LINES: usize = 3;
/// A cue this short (one line) is a sign's word or two: several at once go on one line, " · " between.
const SHORT: usize = 24;

/// What's on screen at `time`: the cues that have started and not ended, one per line. One that says what another
/// says (ignoring case, marks and line breaks: a sign and the narrator reading it, or a file's cue twice) shows once,
/// the longer kept; past three lines, the short ones (signs all over the picture) share one line.
pub fn at(cues: &[Cue], time: f64) -> String {
    let end = cues.partition_point(|cue| cue.start <= time);
    let on: Vec<&Cue> =
        cues[end.saturating_sub(AT_ONCE)..end].iter().filter(|cue| time < cue.end && cue.place.is_none()).collect();
    let keys: Vec<String> = on.iter().map(|c| c.text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()).collect();
    let shown: Vec<&str> = on
        .iter()
        .enumerate()
        .filter(|&(i, _)| {
            let me = &keys[i];   // (one with no letters, "♪ ♪", is shown as it is)
            me.is_empty()
                || !keys.iter().enumerate().any(|(j, other)| j != i && (other.len() > me.len() || j < i) && other.contains(me.as_str()))
        })
        .map(|(_, c)| c.text.as_str())
        .collect();
    if shown.len() <= LINES {
        return shown.join("\n");
    }
    let mut lines: Vec<String> = Vec::new();
    let mut words: Vec<&str> = Vec::new();
    for text in shown {
        if text.chars().count() <= SHORT && !text.contains('\n') {
            words.push(text);
        } else {
            lines.push(text.to_string());
        }
    }
    if !words.is_empty() {
        lines.push(words.join(" · "));
    }
    lines.join("\n")
}

/// The placed captions on screen at `time` (they're not in [`at`]'s), each once.
pub fn placed(cues: &[Cue], time: f64) -> Vec<Sign> {
    let end = cues.partition_point(|cue| cue.start <= time);
    let mut out: Vec<Sign> = Vec::new();
    for cue in &cues[end.saturating_sub(PLACED_AT_ONCE)..end] {
        if let Some(place) = cue.place.filter(|_| time < cue.end) {
            if !out.iter().any(|s| s.text == cue.text && s.place == place) {
                out.push(Sign { text: cue.text.clone(), place });
            }
        }
    }
    out
}

/// A placed caption's box in a picture: its left and right edges' distances in from the picture's sides, its top, and
/// how its lines line up in it (0 left, 0.5 centred, 1 right). The apps draw [`Sign`]s in these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SignBox {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub align: f32,
}

/// The least of the picture's width a placed caption's box has (one at an edge isn't squeezed into a sliver).
pub const SIGN_ROOM: f32 = 0.25;

/// How the picture sits in the player, for [`sign_box`]: its shape (width over height; 0 when it fills the player:
/// stretched, or not known yet) and whether it's zoomed to cover the player (its edges cut) or shown whole (bars).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SignFrame {
    pub aspect: f32,
    pub cover: bool,
}

/// Where `place`'s box goes in a player `width` by `height` (any unit), for a box `tall` high, the picture in it as
/// `frame` has it: its edge or middle on the place's point in the picture (not on the bars round it), at least
/// [`SIGN_ROOM`] of the picture's width wide, and on the part of the picture that's seen.
pub fn sign_box(place: Place, frame: SignFrame, width: f32, height: f32, tall: f32) -> SignBox {
    // (the picture's own size and corner in the player)
    let (pw, ph) = if frame.aspect > 0. && width > 0. && height > 0. {
        if (width / height > frame.aspect) != frame.cover {
            (height * frame.aspect, height)
        } else {
            (width, width / frame.aspect)
        }
    } else {
        (width, height)
    };
    let (ox, oy) = ((width - pw) / 2., (height - ph) / 2.);
    // (the part of it that's seen)
    let (l0, r0, t0, b0) = (ox.max(0.), (ox + pw).min(width), oy.max(0.), (oy + ph).min(height));
    let room = (r0 - l0) * SIGN_ROOM;
    let x = (ox + place.x * pw).clamp(l0, r0);
    let (left, right, align) = if place.across < 0.25 {
        (x.min(r0 - room), width - r0, 0.)
    } else if place.across > 0.75 {
        (l0, (width - x).min(width - l0 - room), 1.)
    } else {
        let half = (x - l0).min(r0 - x).max(room / 2.);
        ((x - half).max(l0), (width - x - half).max(width - r0), 0.5)
    };
    let top = (oy + place.y * ph - tall * place.down).clamp(t0, (b0 - tall).max(t0));
    SignBox { left: left.max(0.), right: right.max(0.), top, align }
}

/// How many cues back a placed one on screen may have started (a screen of signs: a phone's apps, a game's scores).
const PLACED_AT_ONCE: usize = 40;

/// The profile's caption sizes, as (value, label).
pub const SIZES: [(&str, &str); 3] = [("small", "Small"), ("medium", "Medium"), ("large", "Large")];

/// The caption inks, as (value, label, colour as 0xAARRGGBB).
pub const INKS: [(&str, &str, u32); 5] = [
    ("white", "White", 0xFFFF_FFFF),
    ("yellow", "Yellow", 0xFFFF_E066),
    ("cyan", "Cyan", 0xFF6F_E3F2),
    ("green", "Green", 0xFF7C_E38B),
    ("magenta", "Magenta", 0xFFF2_8AE6),
];

/// The box behind captions, as (value, label, how dark, 0 to 1): None draws an edge round the letters instead.
pub const SHADES: [(&str, &str, f64); 5] =
    [("none", "None", 0.), ("light", "Light", 0.35), ("medium", "Medium", 0.6), ("dark", "Dark", 0.85), ("solid", "Solid", 1.)];

/// A box lighter than this isn't drawn: a thin dark edge round the letters instead, so they read over anything.
pub const EDGED_BELOW: f64 = 0.15;

/// The captions' letter size: the design's caption size (`base`) at the profile's `setting`, grown on a big player
/// (`screen`: its short side, in the same units as `base`) up to 1.8 times.
pub fn size(base: f64, setting: &str, screen: f64) -> f64 {
    let scale = match setting {
        "small" => 0.8,
        "large" => 1.3,
        _ => 1.,
    };
    base * scale * (screen / 400.).clamp(1., 1.8)
}

/// An ink's colour (0xAARRGGBB); white for any other name.
pub fn ink(name: &str) -> u32 {
    INKS.iter().find(|(value, ..)| *value == name).map_or(INKS[0].2, |(_, _, colour)| *colour)
}

/// Whether captions on a box this dark (`background`, 0 to 1) are edged instead ([`EDGED_BELOW`]).
pub fn edged(background: f64) -> bool {
    background < EDGED_BELOW
}

/// How thick the edge round the letters is, for a letter `size`.
pub fn edge(size: f64) -> f64 {
    (size / 14.).max(1.2)
}

/// The shade Settings shows for a saved `background` (any number from 0 to 1): None below [`EDGED_BELOW`], as the
/// captions draw it, then the one it's nearest.
pub fn shade(background: f64) -> &'static str {
    match background {
        b if b < EDGED_BELOW => "none",
        b if b < 0.47 => "light",
        b if b < 0.72 => "medium",
        b if b < 0.95 => "dark",
        _ => "solid",
    }
}

/// How dark a shade is; Medium's for any other name.
pub fn shade_value(name: &str) -> f64 {
    SHADES.iter().find(|(value, ..)| *value == name).map_or(0.6, |(_, _, dark)| *dark)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VTT: &str = "WEBVTT\r\n\r\n2\r\n00:00:05.000 --> 00:00:07.500 align:start\r\n<i>Second</i> line\r\n\r\n\
                       1\r\n00:00:01,000 --> 00:00:04,000\r\nFirst\r\n\r\nbad --> 00:00:09.000\r\nskipped\r\n\r\n\
                       00:00:06.000 --> 00:00:06.000\r\nnever ends after it starts\r\n";

    #[test]
    fn parses_vtt_and_srt_times_tags_off_by_start() {
        let cues = parse(VTT);
        assert_eq!(
            cues,
            vec![
                Cue { start: 1., end: 4., text: "First".into(), place: None },
                Cue { start: 5., end: 7.5, text: "Second line".into(), place: None },
            ]
        );
    }

    #[test]
    fn ass_marks_left_in_a_file_are_done_as_ass_means_them() {
        // (JJK's dub signs: "Log\\h\\h——\\hSeptember 2018" was shown as it's written)
        let vtt = "WEBVTT\n\n00:01.000 --> 00:03.000\nLog\\h\\h——\\hSeptember 2018\n\n00:04.000 --> 00:06.000\n{\\an8}{\\i1}Kinema\\NCinema{\\i0} a\\nb\n";
        let texts: Vec<_> = parse(vtt).into_iter().map(|c| c.text).collect();
        assert_eq!(texts, ["Log\u{a0}\u{a0}——\u{a0}September 2018", "Kinema\nCinema a b"]);
        assert_eq!(parse("WEBVTT\n\n00:01.000 --> 00:03.000\nC:\\files {x}\n")[0].text, "C:\\files {x}");
    }

    #[test]
    fn looks() {
        assert_eq!(size(20., "large", 300.), 26.);
        assert_eq!(size(20., "small", 1000.), 20. * 0.8 * 1.8);
        assert_eq!(ink("yellow"), 0xFFFF_E066);
        assert_eq!(ink("purple"), 0xFFFF_FFFF);
        assert!(edged(0.1) && !edged(0.35));
        assert_eq!(shade(0.0), "none");
        assert_eq!(shade(0.5), "medium");
        assert_eq!(shade(0.9), "dark");
        assert_eq!(shade(0.97), "solid");
        assert_eq!(shade_value("light"), 0.35);
    }

    #[test]
    fn what_is_on_screen() {
        let cues = parse(VTT);
        assert_eq!(at(&cues, 0.5), "");
        assert_eq!(at(&cues, 2.), "First");
        assert_eq!(at(&cues, 4.5), "");
        assert_eq!(at(&cues, 6.), "Second line");
        let overlapping = parse("00:00:01.000 --> 00:00:09.000\nA\n\n00:00:02.000 --> 00:00:05.000\nB\n");
        assert_eq!(at(&overlapping, 3.), "A\nB");
    }

    #[test]
    fn a_sign_shows_once_and_many_at_once_share_a_line() {
        // (JJK's signs: the episode's name in the file twice, a sign and the narrator reading it, five signs at once)
        let vtt = "WEBVTT\n\n00:04:45.510 --> 00:04:51.730\n<b>Episode 3: Girl of Steel</b>\n\n00:04:45.510 --> 00:04:51.730\n<b>Episode 3: Girl of Steel</b>\n\n\
            00:20:33.330 --> 00:20:36.920\n<b>West Tokyo City\nEishuu Juvenile Detention Center</b>\n\n00:20:33.830 --> 00:20:35.130\n<i>West Tokyo City,</i>\n\n\
            00:20:30.330 --> 00:20:36.920\n<b>Log: July 2018</b>\n\n00:20:30.890 --> 00:20:36.830\n<i>Log: July 2018.</i>\n\n\
            00:11:27.100 --> 00:11:29.860\nCurses are born from human minds.\n\n00:11:27.990 --> 00:11:30.500\n<b>Broken Van</b>\n\n\
            00:11:27.990 --> 00:11:30.500\n<b>Filth</b>\n\n00:11:27.990 --> 00:11:30.500\n<b>Serves you right</b>\n\n\
            00:11:27.990 --> 00:11:30.500\n<b>Go back to Tokyo</b>\n\n00:11:27.990 --> 00:11:30.500\n<b>Leave</b>\n\n\
            00:30:00.000 --> 00:30:02.000\n♪ ♪\n\n00:30:00.500 --> 00:30:02.000\nLa la\n";
        let cues = parse(vtt);
        assert_eq!(at(&cues, 286.), "Episode 3: Girl of Steel");
        assert_eq!(at(&cues, 1234.), "Log: July 2018\nWest Tokyo City\nEishuu Juvenile Detention Center");
        assert_eq!(at(&cues, 688.5), "Curses are born from human minds.\nBroken Van · Filth · Serves you right · Go back to Tokyo · Leave");
        assert_eq!(at(&cues, 1801.), "♪ ♪\nLa la");
    }
    #[test]
    fn a_placed_captions_box_is_on_its_point_roomy_and_on_the_picture() {
        let all = SignFrame::default();
        let middle = Place { x: 0.5, y: 0.1, across: 0.5, down: 1. };
        assert_eq!(sign_box(middle, all, 1000., 500., 40.), SignBox { left: 0., right: 0., top: 10., align: 0.5 });
        let edge = Place { x: 0.02, y: 0.25, across: 0.5, down: 0. };
        assert_eq!(sign_box(edge, all, 1000., 500., 40.), SignBox { left: 0., right: 855., top: 125., align: 0.5 });
        let left = Place { x: 0.9, y: 0.99, across: 0., down: 0. };
        assert_eq!(sign_box(left, all, 1000., 500., 40.), SignBox { left: 750., right: 0., top: 460., align: 0. });
        let right = Place { x: 0.4, y: 0.5, across: 1., down: 0.5 };
        assert_eq!(sign_box(right, all, 1000., 500., 40.), SignBox { left: 0., right: 600., top: 230., align: 1. });
        // (the same file's picture as the matching aspect gives it: the same box)
        assert_eq!(sign_box(right, SignFrame { aspect: 2., cover: false }, 1000., 500., 40.), sign_box(right, all, 1000., 500., 40.));
    }

    #[test]
    fn a_placed_caption_is_on_the_picture_not_its_bars() {
        // (a 16:9 picture shown whole in a 4:3 player 1600 by 1200: 900 high, bars of 150 above and below)
        let whole = SignFrame { aspect: 16. / 9., cover: false };
        let top = Place { x: 0.5, y: 0.0, across: 0.5, down: 0. };
        assert_eq!(sign_box(top, whole, 1600., 1200., 40.).top, 150.);
        let foot = Place { x: 0.5, y: 1.0, across: 0.5, down: 1. };
        assert_eq!(sign_box(foot, whole, 1600., 1200., 40.).top, 1010.);
        // (a 4:3 picture in a 16:9 player 1600 by 900: 1200 wide, bars of 200 at the sides)
        let narrow = SignFrame { aspect: 4. / 3., cover: false };
        let at_left = Place { x: 0.1, y: 0.5, across: 0., down: 0.5 };
        let b = sign_box(at_left, narrow, 1600., 900., 40.);
        assert_eq!((b.left, b.right), (320., 200.));
        // (zoomed: a 4:3 picture covering a 16:9 player, 1600 wide and 1200 high, 150 cut off above and below)
        let cover = SignFrame { aspect: 4. / 3., cover: true };
        assert_eq!(sign_box(top, cover, 1600., 900., 40.).top, 0.);   // (its top's cut off: kept on what's seen)
        let quarter = Place { x: 0.5, y: 0.25, across: 0.5, down: 0. };
        assert_eq!(sign_box(quarter, cover, 1600., 900., 40.).top, 150.);
    }

    #[test]
    fn a_placed_cue_goes_where_its_file_says_and_out_of_the_foots_lines() {
        let vtt = "WEBVTT\n\n00:01.000 --> 00:05.000 position:47.5%,center line:9.4%,end align:center\nMy legs hurt...\n\n\
                   00:01.000 --> 00:05.000 position:7.2%,line-left line:25%,start align:left\n8: Players\n\n\
                   00:02.000 --> 00:04.000 line:-1\nWho are you?\n\n\
                   00:02.000 --> 00:04.000 position:47.5%,center line:9.4%,end align:center\nMy legs hurt...\n";
        let cues = parse(vtt);
        assert_eq!(at(&cues, 3.), "Who are you?");   // (a line number is the foot's)
        let signs = placed(&cues, 3.);
        assert_eq!(signs.len(), 2);   // (the same sign in the same place once)
        assert_eq!(signs[0], Sign { text: "My legs hurt...".into(), place: Place { x: 0.475, y: 0.094, across: 0.5, down: 1. } });
        assert_eq!(signs[1].place, Place { x: 0.072, y: 0.25, across: 0., down: 0. });
        assert!(placed(&cues, 6.).is_empty());
    }
}
