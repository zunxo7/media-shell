//! Zuni, the assistant: a chat that recommends what to watch and helps find the way around the app (the server asks
//! Claude, `server/zuni.py`). The chat is kept here while the app runs and sent whole each time (text only); an
//! answer's titles come as cards that open the title, and a page it names as a button that opens it.
//!
//! ```
//! use zcore::zuni::{Event, Zuni};
//! use zcore::root::Root;
//! use zcore::screen::{Clock, Device, Effect, Platform};
//!
//! let platform = Platform { device: Device::Phone, model: "Pixel".into(), version_name: "1.0".into(),
//!                           version_code: 1, os: "t".into(), stream: "s".into(), codecs: vec![], hdr: false };
//! let clock = Clock { now: 1_794_657_600., utc_offset: 0 };
//! let mut root = Root::new(platform, "https://host.invalid".into(), clock);
//! let page = root.open(Zuni::default());
//! let turn = root.update::<Zuni>(page, Event::Send { text: "something to watch?".into() }, clock);
//! assert!(matches!(&turn.orders[0].effect,
//!                  Effect::Request { request, .. } if request.url == "https://host.invalid/api/zuni"));
//! ```

use crate::api::{self, Outcome};
use crate::model::{self, Item};
use crate::profile_settings::Setting;
use crate::screen::{AppEvent, Asks, Context, Effect, Reply, Route, Screen};
use serde_json::{json, Value};

/// Where the chat goes.
pub const PATH: &str = "/api/zuni";
/// What's left of the account's asks (`{"left", "of", "per", "resets"}`).
pub const QUOTA: &str = "/api/zuni/quota";
/// The profile's kept chats (`{"chats": [{"id", "title", "updated"}], "quota"}`), asked as the chat opens; one is
/// `CHATS/<id>`.
pub const CHATS: &str = "/api/zuni/chats";
/// The chats list's heading.
pub const CHATS_TITLE: &str = "Chats";
/// The meter shows its warning colour from here down.
pub const LOW: u32 = 5;
/// The assistant's name, the page's title.
pub const NAME: &str = "Zun";
/// The tag on his round button, so it reads as the AI at a glance.
pub const TAG: &str = "AI";
/// What it says before anything's asked.
pub const HELLO: &str = "Hi, I'm Zun. I can find you something to watch, help you around zunflix, or change your settings for you.";
/// What shows while it answers.
pub const THINKING: &str = "Zun is thinking…";
/// The box's words before anything's typed.
pub const PLACEHOLDER: &str = "Ask Zun";
/// Ways to start, as chips, until the first message.
pub const STARTERS: [&str; 4] = ["Something to watch tonight", "A good comedy series", "Make my subtitles bigger", "How do downloads work?"];
/// The chat starts over.
pub const NEW_CHAT: &str = "New chat";
pub const RETRY: &str = "Try again";
/// The most characters one message may have (the server cuts there too).
pub const MOST_TEXT: u32 = 600;
/// The most of the chat sent back each time (the server keeps to the same).
const MOST_TURNS: usize = 20;
/// An answer types itself out, as a chat with Claude does: this many words every TYPE_MS.
pub const TYPE_MS: u32 = 35;
pub const TYPE_WORDS: usize = 2;

/// What happens in the chat.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The chat opened: how many asks are left is asked.
    Opened,
    /// The viewer's message (a typed one, or a starter chip's words).
    Send { text: String },
    /// The last message again, after it failed.
    Retry,
    /// A card under an answer pressed: message `message`'s card `card`.
    OpenTitle { message: u32, card: u32 },
    /// An answer's page button pressed.
    OpenPage { message: u32 },
    /// New chat.
    Clear,
    /// The list of kept chats shown, or put away.
    Chats { open: bool },
    /// A kept chat picked from the list: it opens in place of this one.
    OpenChat { index: u32 },
    /// A kept chat's delete pressed: the first press asks (its row says so), the second deletes it.
    DeleteChat { index: u32 },
    /// A profile is in (signed in, or switched to): whatever the last one had is let go, and this one's chats asked
    /// for, the newest brought back, before Zun's opened. For an app that keeps one Zun throughout (the phone's).
    Profile,
}

/// Exactly what the Zuni page draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub name: String,
    /// The tag on his round button ([`TAG`]).
    pub tag: String,
    /// Its greeting, over the chat (and alone while there's none).
    pub hello: String,
    pub messages: Vec<Message>,
    /// The starter chips: only before the first message.
    pub starters: Vec<String>,
    /// An answer is on its way: the box can't send, and `thinking` shows under the last message.
    pub busy: bool,
    pub thinking: String,
    /// The last message failed: why, and the Try again button's words.
    pub error: Option<String>,
    pub retry: String,
    pub placeholder: String,
    /// The New chat button's words, once there's a chat to start over.
    pub clear: Option<String>,
    /// How many messages are left, for the meter in the chat's head; None until it's known.
    pub quota: Option<Quota>,
    /// The kept chats (newest first), and whether their list shows over the chat.
    pub chats: Vec<ChatRow>,
    pub chats_open: bool,
    pub chats_title: String,
    /// The kept chat showing (None: a new one): the app keeps each one's scroll by it.
    pub chat: Option<String>,
    /// Goes up each time a kept chat is put in (picked, or brought back as Zun opens): the app places it at its
    /// scroll then. A new chat being given its id as its first answer comes isn't one.
    pub loaded: u32,
    /// The kept chats not come yet and nothing said here (asked as the app's in, so this is rare by the time Zun's opened):
    /// a spinner in the chat's place, from the first frame.
    pub loading: bool,
    /// The last answer is still typing itself out (its words come in; its cards and page once it's done): the list
    /// follows it down.
    pub typing: bool,
    /// The most characters the box takes.
    pub most: u32,
}

/// One message: the viewer's (`mine`) or Zuni's, with the titles it means and a page it names.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub mine: bool,
    pub text: String,
    pub cards: Vec<Item>,
    pub page: Option<PageLink>,
}

/// The meter, as Claude's usage: which limit is the nearer ("Hourly", "Daily"), how much of it is used, when it resets
/// ("Resets at 3:40 PM"), and whether it's nearly out.
#[derive(Clone, Debug, PartialEq)]
pub struct Quota {
    pub left: u32,
    pub of: u32,
    /// How much of it is used, 0 to 1 (the bar), and as "68%".
    pub share: f32,
    pub percent: String,
    pub line: String,
    pub resets: Option<String>,
    pub low: bool,
}

/// The server's quota (`{"left", "of", "per", "resets"}`) as the meter words it, `now` and `offset` the clock's.
pub fn quota(o: &Value, now: f64, offset: i32) -> Option<Quota> {
    let left = o.get("left")?.as_u64()? as u32;
    let of = o.get("of")?.as_u64()?.max(1) as u32;
    let line = if o.get("per").and_then(Value::as_str) == Some("day") { "Daily" } else { "Hourly" }.to_string();
    let used = (of - left.min(of)) as f32 / of as f32;
    let resets = o.get("resets").and_then(Value::as_f64).map(|at| {
        let when = crate::dates::time_of_day(at, offset);
        let tomorrow = crate::dates::day(at, offset) != crate::dates::day(now, offset);
        format!("Resets {}at {}", if tomorrow { "tomorrow " } else { "" }, when.to_uppercase())
    });
    Some(Quota { left, of, share: used, percent: format!("{}%", (used * 100.).round() as u32), line, resets, low: left <= LOW })
}

/// A kept chat in the list: its first question, when it was last talked in ("4:10 pm", "Yesterday", "24th Nov"), and
/// whether it's the one showing.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatRow {
    pub title: String,
    pub when: String,
    pub on: bool,
    /// Its delete was pressed once: pressed again, it goes (the row shows its delete as asking).
    pub asking: bool,
    /// Picked and on its way: the row shows it loading till it opens.
    pub loading: bool,
}

/// A page an answer names, as a button: its words and where it goes.
#[derive(Clone, Debug, PartialEq)]
pub struct PageLink {
    pub label: String,
    pub route: Route,
}

#[derive(Debug)]
enum Ask {
    Reply,
    /// The kept chats; `restore`: the newest is opened when they come (the app's first look, nothing here yet).
    Chats { restore: bool },
    /// A kept chat's messages.
    Chat,
    /// A kept chat deleted (its answer needs nothing).
    Deleted,
    /// The next words of the answer typing out.
    Type,
}

/// Zuni's model.
#[derive(Debug, Default)]
pub struct Zuni {
    asks: Asks<Ask>,
    messages: Vec<Message>,
    /// The answer being waited for (a New chat in between: its answer is dropped).
    waiting: Option<u32>,
    error: Option<String>,
    /// The answer typing out: how many characters of it show, and its timer.
    typing: Option<(usize, u32)>,
    quota: Option<Quota>,
    /// The kept chat this one is (None: a new one, made with its first answer), and the kept ones as (id, row).
    chat: Option<String>,
    chats: Vec<(String, ChatRow)>,
    chats_open: bool,
    /// The chats were asked for once this run (the newest opened then, if there was nothing here).
    restored: bool,
    /// The kept chat whose delete was pressed once, and the one picked and on its way.
    deleting: Option<String>,
    opening: Option<String>,
    loaded: u32,
    /// The kept chats have come (or failed to), the newest put in if there was one.
    fetched: bool,
}

/// When a kept chat was last talked in, as the list words it.
fn when(at: f64, cx: &Context) -> String {
    let (day, today) = (crate::dates::day(at, cx.clock.utc_offset), crate::dates::day(cx.clock.now, cx.clock.utc_offset));
    if day == today { crate::dates::time_of_day(at, cx.clock.utc_offset) } else { crate::dates::day_heading(day, today) }
}

/// A kept chat's messages (`{"mine", "text", "titles", "page"}`) as the chat shows them.
pub fn kept(o: &Value) -> Vec<Message> {
    o.get("messages").and_then(Value::as_array).map(|list| {
        list.iter().filter_map(|m| {
            let text = m.get("text")?.as_str()?.to_string();
            let mine = m.get("mine").and_then(Value::as_bool).unwrap_or(false);
            let cards = if mine { vec![] } else { model::items(m, "titles").into_iter().filter(|i| !i.id.is_empty()).collect() };
            Some(Message { mine, text, cards, page: m.get("page").and_then(Value::as_str).and_then(page) })
        }).collect()
    }).unwrap_or_default()
}

/// Where `text` shows up to after `words` more words from `at` (a char boundary): the end of the next words.
fn ahead(text: &str, at: usize, words: usize) -> usize {
    let mut seen = 0;
    let mut in_word = false;
    for (i, c) in text[at..].char_indices() {
        if c.is_whitespace() {
            if in_word {
                seen += 1;
                if seen == words {
                    return at + i;
                }
            }
            in_word = false;
        } else {
            in_word = true;
        }
    }
    text.len()
}

/// The page a name the server sends stands for, with its button's words.
pub fn page(name: &str) -> Option<PageLink> {
    let (label, route) = match name {
        "downloads" => ("Open Downloads", Route::Downloads),
        "history" => ("Open Watch history", Route::History),
        "settings" => ("Open Settings", Route::Settings),
        "search" => ("Open Search", Route::Search),
        "yourtv" => ("Open Your TV", Route::YourTv),
        _ => return None,
    };
    Some(PageLink { label: label.into(), route })
}

/// The settings an answer changed ({"group", "key", "value"}), as the settings take them.
pub fn changes(body: &str) -> Vec<(String, String, Setting)> {
    let Ok(o) = serde_json::from_str::<Value>(body) else { return vec![] };
    let Some(list) = o.get("settings").and_then(Value::as_array) else { return vec![] };
    list.iter()
        .filter_map(|c| {
            let (group, key) = (c.get("group")?.as_str()?, c.get("key")?.as_str()?);
            let value = match c.get("value")? {
                Value::Bool(on) => Setting::Flag { on: *on },
                Value::String(text) => Setting::Text { text: text.clone() },
                Value::Number(n) => Setting::Number { number: n.as_f64()? },
                _ => return None,
            };
            Some((group.to_string(), key.to_string(), value))
        })
        .collect()
}

/// The server's answer as Zuni's message; None when it isn't one.
pub fn answer(body: &str) -> Option<Message> {
    let o: Value = serde_json::from_str(body).ok()?;
    let text = o.get("reply")?.as_str()?.trim().to_string();
    let cards = model::items(&o, "titles").into_iter().filter(|i| !i.id.is_empty() && !i.title.is_empty()).collect();
    let page = o.get("page").and_then(Value::as_str).and_then(page);
    (!text.is_empty()).then_some(Message { mine: false, text, cards, page })
}

impl Zuni {
    fn ask(&mut self, cx: &Context) -> Vec<Effect> {
        let said: Vec<Value> = self.messages[self.messages.len().saturating_sub(MOST_TURNS)..]
            .iter()
            .map(|m| json!({"role": if m.mine { "user" } else { "zuni" }, "text": m.text}))
            .collect();
        let id = self.asks.ask(Ask::Reply);
        self.waiting = Some(id);
        self.error = None;
        let body = json!({"messages": said, "chat": self.chat}).to_string();
        vec![Effect::Request { id, request: api::post(&cx.base, &cx.who(), PATH, body) }]
    }
}

impl Zuni {
    /// A kept chat (`{"id", "messages"}`) put in place of this one.
    fn put_in(&mut self, o: &Value) {
        self.chat = o.get("id").and_then(Value::as_str).map(String::from);
        self.messages = kept(o);
        self.typing = None;
        self.error = None;
        self.loaded = self.loaded.wrapping_add(1);
    }

    fn open_chat(&mut self, id: &str, cx: &Context) -> Vec<Effect> {
        let ask = self.asks.ask(Ask::Chat);
        vec![Effect::Request { id: ask, request: api::get(&cx.base, &cx.who(), &format!("{CHATS}/{}", crate::sections::encode(id)), None) }]
    }
}

impl Screen for Zuni {
    type Event = Event;
    type View = View;

    fn update(&mut self, event: Event, cx: &Context) -> Vec<Effect> {
        match event {
            // (the kept chats and what's left of the asks; the app's first look opens the newest, so a chat outlives a restart)
            Event::Profile => {
                // (what was asked for the last profile: answered to no one)
                let mut asks = std::mem::take(&mut self.asks);
                asks.forget();
                *self = Zuni { asks, loaded: self.loaded, ..Default::default() };
                self.update(Event::Opened, cx)
            }
            Event::Opened => {
                let restore = !self.restored && self.messages.is_empty();
                self.restored = true;
                if restore {
                    self.fetched = false;   // (a spinner again, if an earlier look's ask failed)
                }
                let id = self.asks.ask(Ask::Chats { restore });
                vec![Effect::Request { id, request: api::get(&cx.base, &cx.who(), CHATS, None) }]
            }
            Event::Chats { open } => {
                self.chats_open = open;
                self.deleting = None;
                vec![]
            }
            Event::DeleteChat { index } => {
                let Some((id, _)) = self.chats.get(index as usize).cloned() else { return vec![] };
                if self.deleting.as_deref() != Some(id.as_str()) {
                    self.deleting = Some(id);
                    return vec![];
                }
                // (pressed again: gone from the list, and from the server; the one showing, a new chat in its place)
                self.deleting = None;
                self.chats.retain(|c| c.0 != id);
                if self.chat.as_deref() == Some(id.as_str()) {
                    self.chat = None;
                    self.messages.clear();
                    self.typing = None;
                    self.error = None;
                }
                let ask = self.asks.ask(Ask::Deleted);
                vec![Effect::Request { id: ask, request: api::post(&cx.base, &cx.who(), &format!("{CHATS}/{}/delete", crate::sections::encode(&id)), "{}".into()) }]
            }
            // (the list stays up till the chat's come, then goes: it shows the chat already there, nothing empty between)
            Event::OpenChat { index } => {
                self.deleting = None;
                let Some((id, _)) = self.chats.get(index as usize).cloned() else { return vec![] };
                self.opening = Some(id.clone());
                self.open_chat(&id, cx)
            }
            Event::Send { text } => {
                let text: String = text.trim().chars().take(MOST_TEXT as usize).collect();
                if text.is_empty() || self.waiting.is_some() {
                    return vec![];
                }
                self.typing = None;   // (what's typing out shows whole)
                self.messages.push(Message { mine: true, text, cards: vec![], page: None });
                self.ask(cx)
            }
            Event::Retry => match self.messages.last() {
                Some(last) if last.mine && self.error.is_some() && self.waiting.is_none() => self.ask(cx),
                _ => vec![],
            },
            Event::OpenTitle { message, card } => {
                let item = self.messages.get(message as usize).and_then(|m| m.cards.get(card as usize));
                item.map(|i| vec![Effect::Open { route: Route::Title { id: i.id.clone() } }]).unwrap_or_default()
            }
            Event::OpenPage { message } => {
                let link = self.messages.get(message as usize).and_then(|m| m.page.as_ref());
                link.map(|l| vec![Effect::Open { route: l.route.clone() }]).unwrap_or_default()
            }
            Event::Clear => {
                self.typing = None;
                self.chat = None;
                self.chats_open = false;
                self.messages.clear();
                self.waiting = None;
                self.error = None;
                vec![]
            }
        }
    }

    fn answer(&mut self, id: u32, reply: Reply, cx: &Context) -> Vec<Effect> {
        let ask = self.asks.take(id);
        // (every answer of the server's, a failure's too, says what's left: the meter follows it)
        if let Reply::Response { body, .. } = &reply {
            if let Ok(o) = serde_json::from_str::<Value>(body) {
                if let Some(q) = o.get("quota").and_then(|o| quota(o, cx.clock.now, cx.clock.utc_offset)) {
                    self.quota = Some(q);
                }
            }
        }
        if let Some(Ask::Chats { restore }) = ask {
            self.fetched = true;   // (whatever came: no spinner for good)
            let Some(o) = (match api::outcome(reply, cx.online) {
                Outcome::Body { body, .. } => serde_json::from_str::<Value>(&body).ok(),
                _ => None,
            }) else {
                // (not come: the newest is brought back on the next look instead)
                if restore {
                    self.restored = false;
                }
                return vec![];
            };
            if let Some(q) = o.get("quota").and_then(|q| quota(q, cx.clock.now, cx.clock.utc_offset)) {
                self.quota = Some(q);
            }
            self.chats = o.get("chats").and_then(Value::as_array).map(|list| {
                list.iter().filter_map(|c| {
                    let id = c.get("id")?.as_str()?.to_string();
                    let row = ChatRow { title: c.get("title")?.as_str()?.to_string(), when: when(c.get("updated")?.as_f64()?, cx), on: false, asking: false, loading: false };
                    Some((id, row))
                }).collect()
            }).unwrap_or_default();
            if restore && self.messages.is_empty() && self.waiting.is_none() {
                match (o.get("latest").filter(|l| l.is_object()), self.chats.first().map(|c| c.0.clone())) {
                    (Some(latest), _) => self.put_in(latest),
                    (None, Some(id)) => {
                        self.fetched = false;   // (the newest still to come)
                        return self.open_chat(&id, cx);
                    }
                    (None, None) => {}
                }
            }
            return vec![];
        }
        if let Some(Ask::Chat) = ask {
            self.chats_open = false;
            self.opening = None;
            self.fetched = true;
            let Outcome::Body { body, .. } = api::outcome(reply, cx.online) else { return vec![] };
            let Ok(o) = serde_json::from_str::<Value>(&body) else { return vec![] };
            if self.waiting.is_none() {
                self.put_in(&o);
            }
            return vec![];
        }
        if let Some(Ask::Type) = ask {
            let Some((shown, timer)) = self.typing else { return vec![] };
            let Some(last) = self.messages.last() else { return vec![] };
            if timer != id {
                return vec![];
            }
            let next = ahead(&last.text, shown, TYPE_WORDS);
            if next >= last.text.len() {
                self.typing = None;
                return vec![];
            }
            let timer = self.asks.ask(Ask::Type);
            self.typing = Some((next, timer));
            return vec![Effect::Timer { id: timer, ms: TYPE_MS }];
        }
        let Some(Ask::Reply) = ask else { return vec![] };
        if self.waiting != Some(id) {
            return vec![];
        }
        self.waiting = None;
        match api::outcome(reply, cx.online) {
            Outcome::Body { body, .. } => match answer(&body) {
                Some(message) => {
                    // (the kept chat it went into: the list has it at the top)
                    if let Some(id) = serde_json::from_str::<Value>(&body).ok().and_then(|o| o.get("chat")?.as_str().map(String::from)) {
                        let title = self.chats.iter().find(|c| c.0 == id).map(|c| c.1.title.clone())
                            .or_else(|| self.messages.iter().find(|m| m.mine).map(|m| m.text.chars().take(60).collect()))
                            .unwrap_or_default();
                        self.chats.retain(|c| c.0 != id);
                        self.chats.insert(0, (id.clone(), ChatRow { title, when: when(cx.clock.now, cx), on: false, asking: false, loading: false }));
                        self.chat = Some(id);
                    }
                    self.messages.push(message);
                    let timer = self.asks.ask(Ask::Type);
                    self.typing = Some((0, timer));
                    // (the settings it changed: told to the app, which applies and saves them as Settings would)
                    let told = changes(&body).into_iter().map(|(group, key, value)| Effect::Tell { event: AppEvent::Setting { group, key, value } });
                    std::iter::once(Effect::Timer { id: timer, ms: TYPE_MS }).chain(told).collect()
                }
                None => {
                    self.error = Some("Zun couldn't answer just now. Try again.".into());
                    vec![Effect::Report { place: "zuni".into(), message: "an answer that wasn't one".into() }]
                }
            },
            Outcome::Failed { failure } => {
                self.error = Some(failure.words);
                vec![]
            }
            Outcome::Unchanged => vec![],
        }
    }

    fn view(&self) -> View {
        View {
            name: NAME.into(),
            tag: TAG.into(),
            hello: HELLO.into(),
            messages: {
                let mut all = self.messages.clone();
                if let (Some((shown, _)), Some(last)) = (self.typing, all.last_mut()) {
                    last.text.truncate(shown);
                    last.cards.clear();
                    last.page = None;
                }
                all
            },
            starters: if self.messages.is_empty() { STARTERS.iter().map(|s| s.to_string()).collect() } else { vec![] },
            busy: self.waiting.is_some(),
            thinking: THINKING.into(),
            error: self.error.clone(),
            retry: RETRY.into(),
            placeholder: PLACEHOLDER.into(),
            clear: (!self.messages.is_empty()).then(|| NEW_CHAT.into()),
            quota: self.quota.clone(),
            chats: self.chats.iter().map(|(id, row)| ChatRow { on: self.chat.as_deref() == Some(id.as_str()), asking: self.deleting.as_deref() == Some(id.as_str()),
                loading: self.opening.as_deref() == Some(id.as_str()), ..row.clone() }).collect(),
            chats_open: self.chats_open,
            chats_title: CHATS_TITLE.into(),
            chat: self.chat.clone(),
            loaded: self.loaded,
            loading: !self.fetched && self.messages.is_empty() && self.waiting.is_none(),
            typing: self.typing.is_some(),
            most: MOST_TEXT,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{test_context, Body};

    fn sent(effects: &[Effect]) -> (u32, Value) {
        match &effects[0] {
            Effect::Request { id, request } => match &request.body {
                Some(Body::Text { text, .. }) => (*id, serde_json::from_str(text).unwrap()),
                _ => panic!("no body"),
            },
            other => panic!("not a request: {other:?}"),
        }
    }

    fn ok(body: &str) -> Reply {
        Reply::Response { status: 200, headers: vec![], body: body.into() }
    }

    /// Lets an answer type itself out: each timer fired till none's left; how many ticks it took.
    fn typed(z: &mut Zuni, mut effects: Vec<Effect>, cx: &Context) -> usize {
        let mut ticks = 0;
        while let Some(Effect::Timer { id, ms }) = effects.first().cloned() {
            assert_eq!(ms, TYPE_MS);
            effects = z.answer(id, Reply::Fired, cx);
            ticks += 1;
        }
        ticks
    }

    #[test]
    fn a_message_goes_with_the_chat_so_far_and_its_answer_comes_back_with_cards_and_a_page() {
        let cx = test_context(0.);
        let mut z = Zuni::default();
        assert_eq!(z.view().starters.len(), STARTERS.len());
        let (id, body) = sent(&z.update(Event::Send { text: "  where are my downloads?  ".into() }, &cx));
        assert_eq!(body, json!({"messages": [{"role": "user", "text": "where are my downloads?"}], "chat": null}));
        let v = z.view();
        assert!(v.busy && v.starters.is_empty() && v.clear.is_some());
        // (nothing more goes while it answers)
        assert!(z.update(Event::Send { text: "hello?".into() }, &cx).is_empty());
        let answer = r#"{"reply": "In Downloads.", "titles": [{"id": "cinema-movie-tt1160419", "title": "Dune", "poster": "p.jpg"}, {"id": "", "title": "x"}], "page": "downloads"}"#;
        let typing = z.answer(id, ok(answer), &cx);
        // (it types itself out: no words yet, the cards and page held back till it's done)
        let v = z.view();
        assert!(v.typing && !v.busy && v.messages[1].text.is_empty() && v.messages[1].cards.is_empty() && v.messages[1].page.is_none());
        typed(&mut z, typing, &cx);
        let v = z.view();
        assert!(!v.busy && !v.typing);
        let zuni = &v.messages[1];
        assert_eq!((zuni.mine, zuni.text.as_str(), zuni.cards.len()), (false, "In Downloads.", 1));
        assert_eq!(zuni.page, Some(PageLink { label: "Open Downloads".into(), route: Route::Downloads }));
        assert_eq!(z.update(Event::OpenTitle { message: 1, card: 0 }, &cx), vec![Effect::Open { route: Route::Title { id: "cinema-movie-tt1160419".into() } }]);
        assert_eq!(z.update(Event::OpenPage { message: 1 }, &cx), vec![Effect::Open { route: Route::Downloads }]);
        assert!(z.update(Event::OpenTitle { message: 0, card: 0 }, &cx).is_empty());
        // (the next one carries what was said, Zuni's turn as "zuni")
        let (_, body) = sent(&z.update(Event::Send { text: "thanks".into() }, &cx));
        assert_eq!(body["messages"][1], json!({"role": "zuni", "text": "In Downloads."}));
    }

    #[test]
    fn a_failure_says_why_and_try_again_sends_it_once_more() {
        let cx = test_context(0.);
        let mut z = Zuni::default();
        let (id, _) = sent(&z.update(Event::Send { text: "hi".into() }, &cx));
        z.answer(id, Reply::Response { status: 429, headers: vec![], body: r#"{"error": "Zun needs a break. Try again a bit later."}"#.into() }, &cx);
        assert_eq!(z.view().error.as_deref(), Some("Zun needs a break. Try again a bit later."));
        let (_, body) = sent(&z.update(Event::Retry, &cx));
        assert_eq!(body["messages"].as_array().unwrap().len(), 1);
        assert!(z.view().error.is_none() && z.view().busy);
    }

    #[test]
    fn a_new_chat_drops_the_answer_still_coming_and_long_messages_are_cut() {
        let cx = test_context(0.);
        let mut z = Zuni::default();
        let (id, _) = sent(&z.update(Event::Send { text: "x".repeat(900) }, &cx));
        assert_eq!(z.view().messages[0].text.chars().count(), MOST_TEXT as usize);
        z.update(Event::Clear, &cx);
        z.answer(id, ok(r#"{"reply": "late", "titles": [], "page": "none"}"#), &cx);
        let v = z.view();
        assert!(v.messages.is_empty() && !v.busy && v.clear.is_none());
        assert!(z.update(Event::Send { text: "   ".into() }, &cx).is_empty());
    }

    #[test]
    fn an_answer_types_out_a_couple_of_words_at_a_time_and_a_new_message_shows_it_whole() {
        let cx = test_context(0.);
        let mut z = Zuni::default();
        let (id, _) = sent(&z.update(Event::Send { text: "hi".into() }, &cx));
        let typing = z.answer(id, ok(r#"{"reply": "one two three four five", "titles": [], "page": "none"}"#), &cx);
        let Some(Effect::Timer { id: tick, .. }) = typing.first().cloned() else { panic!("no typing") };
        z.answer(tick, Reply::Fired, &cx);
        assert_eq!(z.view().messages[1].text, "one two");
        // (the viewer says something meanwhile: the answer shows whole, and the old timer's tick does nothing)
        let after = z.update(Event::Send { text: "next".into() }, &cx);
        assert!(!z.view().typing);
        assert_eq!(z.view().messages[1].text, "one two three four five");
        assert!(z.answer(tick, Reply::Fired, &cx).is_empty());
        assert_eq!(sent(&after).1["messages"][1]["text"], "one two three four five");
        assert_eq!(ahead("one two three", 0, 2), 7);
        assert_eq!(ahead("one", 0, 2), 3);
    }

    #[test]
    fn the_meter_says_whats_left_and_when_more_come() {
        let cx = test_context(0.);
        let mut z = Zuni::default();
        let Effect::Request { id, request } = z.update(Event::Opened, &cx).remove(0) else { panic!("no ask") };
        assert!(request.url.ends_with(CHATS));
        z.answer(id, ok(r#"{"chats": [], "quota": {"left": 40, "of": 40, "per": "hour", "resets": null}}"#), &cx);
        let q = z.view().quota.unwrap();
        assert_eq!((q.line.as_str(), q.percent.as_str(), q.resets, q.low, q.share), ("Hourly", "0%", None, false, 0.0));
        // (an answer brings it along; a failure too)
        let (id, _) = sent(&z.update(Event::Send { text: "hi".into() }, &cx));
        z.answer(id, Reply::Response { status: 429, headers: vec![], body: r#"{"error": "Zun needs a break.", "quota": {"left": 0, "of": 150, "per": "day", "resets": 3600}}"#.into() }, &cx);
        let q = z.view().quota.unwrap();
        assert_eq!((q.line.as_str(), q.percent.as_str(), q.resets.as_deref(), q.low), ("Daily", "100%", Some("Resets at 1:00 AM"), true));
    }

    #[test]
    fn the_newest_kept_chat_comes_back_on_the_first_look_and_others_open_from_the_list() {
        let cx = test_context(0.);
        let mut z = Zuni::default();
        let Effect::Request { id, .. } = z.update(Event::Opened, &cx).remove(0) else { panic!("no ask") };
        let list = r#"{"chats": [{"id": "aaaaaaaaaaaa", "title": "something like dune", "updated": 0}, {"id": "bbbbbbbbbbbb", "title": "a comedy", "updated": 0}], "quota": null}"#;
        let Some(Effect::Request { id: open, request }) = z.answer(id, ok(list), &cx).first().cloned() else { panic!("the newest isn't opened") };
        assert!(request.url.ends_with("/api/zuni/chats/aaaaaaaaaaaa"));
        z.answer(open, ok(r#"{"id": "aaaaaaaaaaaa", "messages": [{"mine": true, "text": "something like dune"}, {"mine": false, "text": "Arrival.", "titles": [{"id": "cinema-movie-tt2543164", "title": "Arrival"}], "page": "downloads"}]}"#), &cx);
        let v = z.view();
        assert_eq!((v.messages.len(), v.messages[1].cards.len(), v.chats.len(), v.chats[0].on), (2, 1, 2, true));
        assert!(v.messages[1].page.is_some());
        // (the next message goes into that chat)
        assert_eq!(sent(&z.update(Event::Send { text: "more".into() }, &cx)).1["chat"], "aaaaaaaaaaaa");
        // (a second look doesn't open one again; New chat starts without one)
        z.update(Event::Clear, &cx);
        let Effect::Request { id, .. } = z.update(Event::Opened, &cx).remove(0) else { panic!() };
        assert!(z.answer(id, ok(list), &cx).is_empty());
        z.update(Event::Chats { open: true }, &cx);
        assert!(z.view().chats_open);
        let Some(Effect::Request { id, request }) = z.update(Event::OpenChat { index: 1 }, &cx).first().cloned() else { panic!() };
        assert!(request.url.ends_with("/bbbbbbbbbbbb") && z.view().chats_open && z.view().chats[1].loading);   // (up, loading, till it's come)
        z.answer(id, ok(r#"{"id": "bbbbbbbbbbbb", "messages": [{"mine": true, "text": "comedy"}]}"#), &cx);
        assert!(!z.view().chats_open && z.view().messages[0].text == "comedy");
    }

    #[test]
    fn a_kept_chat_is_deleted_on_the_second_press_and_the_one_showing_makes_way() {
        let cx = test_context(0.);
        let mut z = Zuni::default();
        let Effect::Request { id, .. } = z.update(Event::Opened, &cx).remove(0) else { panic!() };
        let list = r#"{"chats": [{"id": "aaaaaaaaaaaa", "title": "dune", "updated": 0}, {"id": "bbbbbbbbbbbb", "title": "comedy", "updated": 0}]}"#;
        let Some(Effect::Request { id: open, .. }) = z.answer(id, ok(list), &cx).first().cloned() else { panic!() };
        z.answer(open, ok(r#"{"id": "aaaaaaaaaaaa", "messages": [{"mine": true, "text": "dune"}]}"#), &cx);
        assert!(z.update(Event::DeleteChat { index: 0 }, &cx).is_empty());
        assert!(z.view().chats[0].asking);
        let Some(Effect::Request { request, .. }) = z.update(Event::DeleteChat { index: 0 }, &cx).first().cloned() else { panic!("not deleted") };
        assert!(request.url.ends_with("/api/zuni/chats/aaaaaaaaaaaa/delete"));
        let v = z.view();
        assert_eq!((v.chats.len(), v.chats[0].title.as_str(), v.messages.len()), (1, "comedy", 0));
        // (asking is put away with the list)
        z.update(Event::DeleteChat { index: 0 }, &cx);
        z.update(Event::Chats { open: false }, &cx);
        assert!(!z.view().chats[0].asking);
    }

    #[test]
    fn the_newest_comes_whole_with_the_list_and_only_a_chat_put_in_counts_as_loaded() {
        let cx = test_context(0.);
        let mut z = Zuni::default();
        assert!(z.view().loading);   // (from the start, before anything's asked)
        let Effect::Request { id, .. } = z.update(Event::Opened, &cx).remove(0) else { panic!() };
        assert!(z.view().loading);
        let list = r#"{"chats": [{"id": "aaaaaaaaaaaa", "title": "dune", "updated": 0}], "latest": {"id": "aaaaaaaaaaaa", "messages": [{"mine": true, "text": "dune"}, {"mine": false, "text": "Arrival."}]}}"#;
        assert!(z.answer(id, ok(list), &cx).is_empty());   // (no second ask)
        let v = z.view();
        assert_eq!((v.loading, v.loaded, v.messages.len(), v.chat.as_deref()), (false, 1, 2, Some("aaaaaaaaaaaa")));
        // (a new chat given its id by its first answer: not loaded again)
        z.update(Event::Clear, &cx);
        let (id, _) = sent(&z.update(Event::Send { text: "hi".into() }, &cx));
        z.answer(id, ok(r#"{"reply": "Hi.", "titles": [], "page": "none", "chat": "bbbbbbbbbbbb"}"#), &cx);
        assert_eq!((z.view().loaded, z.view().chat.as_deref()), (1, Some("bbbbbbbbbbbb")));
        // (nothing kept yet: no wait)
        let mut fresh = Zuni::default();
        let Effect::Request { id, .. } = fresh.update(Event::Opened, &cx).remove(0) else { panic!() };
        fresh.answer(id, ok(r#"{"chats": [], "latest": null}"#), &cx);
        assert!(!fresh.view().loading);
    }

    #[test]
    fn a_first_look_that_failed_brings_the_newest_back_on_the_next() {
        let cx = test_context(0.);
        let mut z = Zuni::default();
        let Effect::Request { id, .. } = z.update(Event::Opened, &cx).remove(0) else { panic!() };
        z.answer(id, Reply::Response { status: 401, headers: vec![], body: "{}".into() }, &cx);
        assert!(!z.view().loading);
        let Effect::Request { id, .. } = z.update(Event::Opened, &cx).remove(0) else { panic!() };
        assert!(z.view().loading);
        let list = r#"{"chats": [{"id": "aaaaaaaaaaaa", "title": "dune", "updated": 0}], "latest": {"id": "aaaaaaaaaaaa", "messages": [{"mine": true, "text": "dune"}]}}"#;
        z.answer(id, ok(list), &cx);
        assert_eq!((z.view().loading, z.view().loaded, z.view().messages.len()), (false, 1, 1));
        // (looked again: nothing put in twice)
        let Effect::Request { id, .. } = z.update(Event::Opened, &cx).remove(0) else { panic!() };
        z.answer(id, ok(list), &cx);
        assert_eq!(z.view().loaded, 1);
    }

    #[test]
    fn a_profile_in_lets_the_last_ones_chat_go_and_brings_its_own_newest() {
        let cx = test_context(0.);
        let mut z = Zuni::default();
        let Effect::Request { id, .. } = z.update(Event::Opened, &cx).remove(0) else { panic!() };
        let list = r#"{"chats": [{"id": "aaaaaaaaaaaa", "title": "dune", "updated": 0}], "latest": {"id": "aaaaaaaaaaaa", "messages": [{"mine": true, "text": "dune"}]}}"#;
        z.answer(id, ok(list), &cx);
        let (old, _) = sent(&z.update(Event::Send { text: "more".into() }, &cx));
        let Effect::Request { id, .. } = z.update(Event::Profile, &cx).remove(0) else { panic!() };
        let v = z.view();
        assert!(v.messages.is_empty() && v.chats.is_empty() && v.loading && !v.busy);
        assert!(z.answer(old, ok(r#"{"reply": "Arrival.", "titles": [], "page": "none", "chat": "aaaaaaaaaaaa"}"#), &cx).is_empty());
        assert!(z.view().messages.is_empty());   // (the last profile's answer, dropped)
        let mine = r#"{"chats": [{"id": "bbbbbbbbbbbb", "title": "heat", "updated": 0}], "latest": {"id": "bbbbbbbbbbbb", "messages": [{"mine": true, "text": "heat"}]}}"#;
        z.answer(id, ok(mine), &cx);
        let v = z.view();
        assert_eq!((v.loaded, v.chat.as_deref(), v.loading), (2, Some("bbbbbbbbbbbb"), false));   // (counted on from the last)
    }

    #[test]
    fn only_the_last_turns_are_sent_back() {
        let cx = test_context(0.);
        let mut z = Zuni::default();
        for n in 0..15 {
            let (id, _) = sent(&z.update(Event::Send { text: format!("q{n}") }, &cx));
            let typing = z.answer(id, ok(&format!(r#"{{"reply": "a{n}", "titles": [], "page": "none"}}"#)), &cx);
            typed(&mut z, typing, &cx);
        }
        let (_, body) = sent(&z.update(Event::Send { text: "last".into() }, &cx));
        let said = body["messages"].as_array().unwrap();
        assert_eq!(said.len(), MOST_TURNS);
        assert_eq!(said.last().unwrap()["text"], "last");
    }
}
