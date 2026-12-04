//! Zuni, the assistant: a floating bubble that opens a chat panel, a chat that recommends what to watch and shows the way around the app. Everything it says and
//! does is the core's (`zcore::zuni`); this draws its view.
use super::*;
use zcore::zuni::{Event, Message};

/// The bubble's size, the panel's, its head and the composer with the room round it.
const BUBBLE: f32 = 56.;
const ZUNI_CHIP: f32 = 30.;
/// A chat picture, and the room it and its gap take beside a bubble.
const FACE: f32 = 28.;
/// The gaps between bubbles: within a run from one sender, and from one sender to the other; a one-line bubble's height.
const RUN: f32 = t::SPACE_4;
const TURN: f32 = t::SPACE_16;
const BUBBLE_H: f32 = 41.;
const SIDE: f32 = FACE + t::SPACE_8;
const PANEL_W: f32 = 400.;
const PANEL_H: f32 = 600.;
const HEAD_H: f32 = t::K_ZUNI_HEAD;
const COMPOSER: f32 = t::S_FIELD_SEARCH + t::SPACE_16 * 2.;
/// The line over the box saying what's left of his asks.
const METER_H: f32 = 56.;
const FIELD: &str = "zuni-input";
/// The head's round buttons (menu or Back, close): between the S and M buttons, their glyphs drawn alike.
const ROUND: f32 = t::K_ZUNI_HEAD_BUTTON;
const ROUND_GLYPH: f32 = t::K_ZUNI_HEAD_GLYPH;

impl Pages {
    /// The chat's scroll, as ChatGPT keeps it: each chat where it was left (its end the first time it's seen), placed
    /// as it comes in, before it shows, so nothing jumps; new words followed only while the list is at its foot.
    pub(super) fn zuni_tick(&mut self, kit: &mut crate::kit::Kit) {
        // (a bubble or list fading out: frames till it's taken away, or it'd stay there unseen; never for good: past 600 ms
        // it's taken as gone, even if nothing drew it away, say the page under the player)
        let (shown, since, gen) = self.zuni_bubble.get();
        if let (true, Some(at)) = (shown, since) {
            if at.elapsed().as_millis() > 600 { self.zuni_bubble.set((false, None, gen)) } else { kit.dirty = true }
        }
        let (shown, since, gen) = self.zuni_chats_shown.get();
        if let (true, Some(at)) = (shown, since) {
            if at.elapsed().as_millis() > 600 { self.zuni_chats_shown.set((false, None, gen)) } else { kit.dirty = true }
        }
        let (seen, mine, chat) = {
            let v = self.zuni.view();
            ((v.messages.len(), v.busy, v.error.is_some(), v.messages.last().map_or(0, |m| m.text.len()), v.chats_open, v.chats.iter().position(|c| c.on)),
             v.messages.last().is_some_and(|m| m.mine), v.chat.clone().unwrap_or_default())
        };
        // (asked once a profile's in, not as he's opened: his chat is there, in place, before anyone looks. Each
        // profile's pages are fresh, so each asks its own)
        if !self.zuni_fetched && self.signed_in && self.me.is_some() {
            self.zuni_fetched = true;
            self.zuni.send(Event::Opened);
        }
        if !self.zuni_open {
            return;
        }
        let key = k("zuni-list");
        if !kit.scroll_ready(key) {
            return;   // (not built yet, or a place for it waiting for its build: nothing's where it's to be yet)
        }
        let st = kit.scroll_of(key);
        // (new words: followed only while the list is at its foot, never against a scroll being made; a message of the
        // viewer's, or Zun starting to think, brings it down. The kept chats shown or put away move nothing)
        let at_foot = st.pos >= st.max - 48.;
        if std::mem::take(&mut self.zuni_placed) {
            self.zuni_seen = seen;   // (a chat just placed: what it brought is where it was put, not new words)
        } else if seen != self.zuni_seen {
            let was = self.zuni_seen;
            self.zuni_seen = seen;
            let only_list = (seen.0, seen.1, seen.2, seen.3, seen.5) == (was.0, was.1, was.2, was.3, was.5);
            let asked = (seen.0 != was.0 && mine) || (seen.1 && !was.1);
            if !only_list && (asked || at_foot || self.zuni_follow.is_some()) {
                self.zuni_follow = Some((-1., 0, false));
            }
        }
        if let Some((last, steady, _)) = self.zuni_follow {
            if last >= 0. && st.pos < last - 48. {
                self.zuni_follow = None;   // (the viewer scrolled up meanwhile: they're left there)
            } else {
                if st.max > st.pos {
                    kit.scroll_smooth(key, st.max, 140, 400.);
                }
                self.zuni_follow = if st.max == last && steady >= 12 { None } else { Some((st.max, if st.max == last { steady + 1 } else { 0 }, false)) };
                if self.zuni_follow.is_some() {
                    kit.dirty = true;
                }
            }
        }
        // (where this chat is scrolled to, kept for when it's back)
        // (left at its foot: its foot again, whatever's come since)
        if self.zuni_follow.is_none() && !seen.4 && st.built_at >= 0. {
            self.zuni_spots.insert(chat, if st.pos >= st.max - 4. { f32::MAX } else { st.pos });
        }
    }

    /// Each new view of the navigation's, before it's drawn: Zun just opened is placed where his chat was left (its
    /// end the first time), so the first frame of him already shows it there; and what's left of his asks is asked.
    pub(super) fn zuni_nav_seen(app: &mut App) {
        let open = app.pages.sheet() == Some(Sheet::Zuni);
        if open == app.pages.zuni_open {
            return;
        }
        let pages = &mut app.pages;
        pages.zuni_open = open;
        if !open {
            return;
        }
        pages.zuni.send(Event::Opened);
        let chat = pages.zuni.view().chat.clone().unwrap_or_default();
        let spot = pages.zuni_spots.get(&chat).copied().unwrap_or(f32::MAX);
        pages.zuni_follow = None;
        pages.zuni_placed = true;
        app.kit.place_scroll(k("zuni-list"), spot);
    }

    /// Each new view of Zun's, as it's put in and before it's drawn: a kept chat just put in (picked, or brought back)
    /// is placed where it was left, or at its end the first time. So no frame shows it anywhere else.
    pub(super) fn zuni_seen_view(app: &mut App) {
        let (loaded, chat) = { let v = app.pages.zuni.view(); (v.loaded, v.chat.clone().unwrap_or_default()) };
        let pages = &mut app.pages;
        if loaded != pages.zuni_loaded {
            pages.zuni_loaded = loaded;
            pages.zuni_follow = None;
            pages.zuni_placed = true;
            let spot = pages.zuni_spots.get(&chat).copied().unwrap_or(f32::MAX);
            pages.zuni_spot_for = Some(chat);
            app.kit.place_scroll(k("zuni-list"), spot);
        } else if pages.zuni_spot_for.as_deref() != Some(chat.as_str()) {
            pages.zuni_spot_for = Some(chat);   // (a new chat given its id by its first answer: the same chat)
        }
    }

    /// His bubble, floating at the window's bottom right while the core says it shows and the profile hasn't hidden him
    /// (Settings → Playback), an "AI" tag on its top right edge: a click opens the chat. It fades in, and out as it goes
    /// (kept a moment, not pressable).
    pub(super) fn zuni_bubble(&self, app: &App) -> Option<El> {
        let (shown, since, gen) = self.zuni_bubble.get();
        let live = self.nav.view().zuni && crate::profile_settings::zun();
        let leaving = !live;
        // (coming up, from nothing or while fading out: a new one, so it fades in; the kit never fades back in one that
        // faded out)
        let gen = if live && (!shown || since.is_some()) { gen.wrapping_add(1) } else { gen };
        if live {
            self.zuni_bubble.set((true, None, gen));
        } else if shown {
            let at = since.unwrap_or_else(Instant::now);
            if at.elapsed().as_millis() > 260 {
                self.zuni_bubble.set((false, None, gen));
                return None;
            }
            self.zuni_bubble.set((true, Some(at), gen));
        } else {
            return None;
        }
        let key = format!("zuni-bubble-{gen}");
        let hot = !leaving && app.kit.hover_within(k(&key));
        // (the disc and its tag in one box, the tag's room past the disc's corner inside it: they fade as one, nothing of
        // the tag cut off as it goes)
        let out = t::K_ZUNI_TAG_OUT;
        let disc = el().key(&key).at(f32::NAN, f32::NAN, t::SPACE_24 - out, t::SPACE_24).size(BUBBLE + out, BUBBLE + out)
            // (growing in as the phone's does)
            .anim(if leaving { Anim::FadeOut(200) } else { Anim::Pop(0.6, (BUBBLE + out) / 2.) })
            .kid(col().at(0., f32::NAN, f32::NAN, 0.).size(BUBBLE, BUBBLE).radius(BUBBLE / 2.).center()
                .bg(if hot { lerp(t::C_WHITE, t::C_BLACK, 0.08) } else { t::C_WHITE })
                .kid(icon("zun", t::K_ZUNI_BUBBLE_GLYPH, t::C_BLACK)))
            // (the AI tag: a white pill, black bold letters, ringed in the page's colour so it stands off the disc)
            // (each pill a row with its own padding, as the size pill: padding on the words themselves wasn't counted,
            // and the white ran out past its ring)
            .kid(row().at(f32::NAN, 0., 0., f32::NAN).pad(t::K_ZUNI_TAG_RING).radius(t::R_PILL).bg(t::C_PAGE).decorative()
                .kid(row().pad4(t::K_ZUNI_TAG_PAD, t::K_ZUNI_TAG_PAD_Y, t::K_ZUNI_TAG_PAD, t::K_ZUNI_TAG_PAD_Y).items_center().radius(t::R_PILL).bg(t::C_WHITE)
                    // (the size pill's letters: its natural line, not the mark's tight one; centred in their box, which
                    // runs a little wider than they do)
                    .kid(text(self.zuni.view().tag.as_str(), centred(ts(t::T_BADGE, Font::Bold, t::C_BLACK, 1))))));
        Some(if leaving { disc.decorative() } else { tap(disc, t::PRESS_ROUND, |a| a.pages.open_sheet(Sheet::Zuni)) })
    }

    /// The chat as a panel over the window's bottom right: his name, New chat and close; the greeting and, before a
    /// first message, the starters; the chat, the viewer's on the right and Zuni's on the left with its titles and page
    /// button under it; the box along the foot.
    pub(super) fn zuni_panel(&self, app: &App, leaving: bool) -> El {
        let v = self.zuni.view();
        let w_ = PANEL_W.min(app.kit.width - t::SPACE_24 * 2.);
        let h_ = PANEL_H.min(app.kit.height - crate::WINDOW_STRIP - t::SPACE_24 * 2.);
        let inner = w_ - t::SPACE_16 * 2.;
        let mut list = col().w(inner).no_shrink().pad4(0., t::SPACE_4, 0., t::SPACE_16)
            .kid(row().fill_w().items_end().gap(t::SPACE_8).kid(zun_face()).kid(bubble(app, &v.hello, false, inner - SIDE)));
        if !v.starters.is_empty() {
            // (suggestions, not messages: outlined, small, and they wrap)
            let chips = v.starters.iter().enumerate().map(|(i, s)| {
                let said = s.clone();
                let key = format!("zuni-starter-{i}");
                let hot = ds::hot(app, &key);
                tap(
                    // (with the phone's spark)
                    row().key(&key).h(ZUNI_CHIP).pad_xy(t::SPACE_12, 0.).radius(ZUNI_CHIP / 2.).center().gap(t::SPACE_6).no_shrink().border(t::S_HAIRLINE, if hot { t::C_LINE2 } else { t::C_LINE })
                        .bg(if hot { w(t::W07) } else { 0 })
                        .kid(icon("sparkles", 14., ds::accent()))
                        .kid(line(s.as_str(), t::T_NOTE, Font::Medium, w(t::W80))),
                    t::PRESS_CHIP,
                    move |a| a.pages.zuni.send(Event::Send { text: said.clone() }),
                )
            }).collect();
            list = list.kid(row().fill_w().wrap().gap(t::SPACE_8).pad4(SIDE, 0., 0., 0.).margin(0., t::SPACE_10, 0., 0.).kids(chips));
        }
        for (i, m) in v.messages.iter().enumerate() {
            // (a run from one sender sits close; a change of sender, further; his picture only under a run's last)
            let after = if i == 0 { None } else { Some(v.messages[i - 1].mine) };
            let last = v.messages.get(i + 1).is_none_or(|n| n.mine != m.mine);
            let gap = if after == Some(m.mine) { RUN } else { TURN };
            list = list.kid(self.message(app, i, m, inner, last).margin(0., gap, 0., 0.));
        }
        if v.busy {
            list = list.kid(row().items_end().gap(t::SPACE_8).margin(0., TURN, 0., 0.).kid(zun_face())
                .kid(row().h(BUBBLE_H).pad_xy(t::SPACE_14, 0.).radius(ds::R_LG).bg(ds::surface(1)).items_center().gap(t::SPACE_10)
                    .kid(spinner(t::K_PAGE_FIELD_END, w(t::W60)))
                    .kid(line(&v.thinking, t::T_NOTE, Font::Sans, w(t::W60)))));
        }
        if let Some(error) = &v.error {
            list = list.kid(col().fill_w().gap(t::SPACE_10).items_start().pad4(SIDE, 0., 0., 0.).margin(0., TURN, 0., 0.)
                .kid(ds::error_text(error, false).fill_w())
                .kid(ds::button(app, "zuni-retry", ds::Kind::Secondary, ds::Size::S, Some("rotate_ccw"), &v.retry, |a| a.pages.zuni.send(Event::Retry))));
        }
        let clear = v.clear.as_ref().map(|label| ds::button(app, "zuni-clear", ds::Kind::Secondary, ds::Size::M, None, label, |a| {
            a.pages.zuni.send(Event::Clear);
            a.pages.zuni_chat += 1;
            a.kit.set_text(FIELD, "");
        }));
        let open = v.chats_open;
        let menu = ds::round_button(app, "zuni-menu", ds::Kind::Secondary, ROUND, ROUND_GLYPH, if open { "back" } else { "menu" },
            move |a| a.pages.zuni.send(Event::Chats { open: !open }));
        let buttons = row().cover().items_center().pad4(t::SPACE_12, 0., t::SPACE_12, 0.)
            .kid(menu)
            .kid(el().grow())
            .maybe(if open { None } else { clear.map(|c| c.margin(0., 0., t::SPACE_6, 0.)) })
            .kid(ds::round_button(app, "zuni-close", ds::Kind::Secondary, ROUND, t::K_ZUNI_CLOSE_GLYPH, "close", |a| a.pages.close_sheet()));
        // (the chats' name in the middle of the head, whatever's at its sides)
        let head = el().fill_w().h(HEAD_H)
            .maybe(open.then(|| el().cover().center().decorative().anim(Anim::Fade(180))
                .kid(line(v.chats_title.as_str(), t::T_BODY, Font::Medium, t::C_WHITE))))
            .kid(buttons);
        // (the meter's room kept from the start: it fades in as its numbers come, nothing moves)
        let list_h = h_ - HEAD_H - COMPOSER - METER_H;
        let panel = col().key("zuni-panel").at(f32::NAN, f32::NAN, t::SPACE_24, t::SPACE_24).size(w_, h_).radius(t::K_PAGE_DIALOG_RADIUS).clip().bg(t::C_RAISED)
            .anim(if leaving { Anim::PageOut } else { Anim::Page })
            .kid(head)
            // (a column, as shell's scroller: the list keeps its whole height, so the kit never leaves it out as it scrolls)
            // (the kept chats go over the chat, not in its place: the chat stays built underneath, where it was scrolled)
            .kid(el().key("zuni-body").fill_w().h(list_h).no_shrink()
                .kid(col().key("zuni-list").cover().scroll_y().pad4(t::SPACE_16, 0., t::SPACE_16, 0.)
                    .kid(list.key(&format!("zuni-chat-{}", self.zuni_chat)).anim(Anim::Fade(240))))
                .maybe(self.chats_over(app, v, w_, list_h))
                // (his chats not come yet: a spinner in the chat's place from the first frame, then the chat, already in place)
                .maybe(v.loading.then(||
                    el().key("zuni-loading").cover().bg(t::C_RAISED).center().kid(spinner(t::K_PAGE_FIELD_END, w(t::W60))))))
            // (the room round it on a holder: the meter itself exactly the box's width, its share at the bar's right end)
            .kid(el().fill_w().h(METER_H).pad4(t::SPACE_16, t::SPACE_8, t::SPACE_16, 0.)
                .maybe(v.quota.as_ref().map(|q| meter(q, inner).key("zuni-meter").anim(Anim::Fade(220)))))
            .kid(self.composer(app, inner));
        let layer = el().key("zuni-layer").cover().kid(panel);
        if leaving { layer.decorative() } else { layer }
    }

    /// The kept chats over the chat while they show, and a moment after as they fade out.
    fn chats_over(&self, app: &App, v: &zcore::zuni::View, w_: f32, h_: f32) -> Option<El> {
        let (shown, since, gen) = self.zuni_chats_shown.get();
        // (opened, from nothing or while fading out: a new one, so it fades in; one that faded out would stay unseen)
        let gen = if v.chats_open && (!shown || since.is_some()) { gen.wrapping_add(1) } else { gen };
        let leaving = if v.chats_open {
            self.zuni_chats_shown.set((true, None, gen));
            false
        } else if shown {
            let at = since.unwrap_or_else(Instant::now);
            if at.elapsed().as_millis() > 220 {
                self.zuni_chats_shown.set((false, None, gen));
                return None;
            }
            self.zuni_chats_shown.set((true, Some(at), gen));
            true
        } else {
            return None;
        };
        let over = el().key(&format!("zuni-chats-over-{gen}")).cover().anim(if leaving { Anim::FadeOut(200) } else { Anim::Fade(200) }).kid(chats_list(app, v, w_, h_));
        Some(if leaving { over.decorative() } else { over })
    }

    /// One message: the viewer's at the right (the accent), Zuni's at the left on the panel; under Zuni's, its titles
    /// as poster cards and its page as a button.
    fn message(&self, app: &App, at: usize, m: &Message, width: f32, last: bool) -> El {
        let said = width - SIDE;
        // (both pictures at the bubble's foot, the same size and gap; a run's other bubbles keep the room)
        let face = |face: Option<El>| face.unwrap_or_else(|| el().size(FACE, FACE).no_shrink());
        if m.mine {
            return row().fill_w().justify_end().items_end().gap(t::SPACE_8)
                .kid(bubble(app, &m.text, true, said)).kid(face(last.then(|| avatar(self.me.as_ref(), FACE, FACE / 2.))));
        }
        let mut side = col().gap(RUN).kid(row().fill_w().items_end().gap(t::SPACE_8).kid(face(last.then(zun_face))).kid(bubble(app, &m.text, false, said)));
        if !m.cards.is_empty() {
            // (two to a row, filling the room beside his picture)
            let card = ((said - SIDE - t::S_CARD_GAP) / 2.).floor();
            let cards = m.cards.iter().enumerate().map(|(i, item)| {
                poster_card(&format!("zuni-{at}-{i}-{}", item.id), item, card, move |a| a.pages.zuni.send(Event::OpenTitle { message: at as u32, card: i as u32 }))
            }).collect();
            side = side.kid(row().w(said).wrap().gap(t::S_CARD_GAP).pad4(SIDE, t::SPACE_4, 0., t::SPACE_4).kids(cards));
        }
        if let Some(link) = &m.page {
            side = side.kid(row().pad4(SIDE, 0., 0., 0.).kid(ds::button(app, &format!("zuni-page-{at}"), ds::Kind::Primary, ds::Size::S, Some("chevron_right"), &link.label, move |a| a.pages.zuni.send(Event::OpenPage { message: at as u32 }))));
        }
        side.fill_w()
    }

    /// The box along the foot: the field and Send (Enter too); nothing goes while an answer is coming or nothing's typed.
    fn composer(&self, app: &App, grid_w: f32) -> El {
        let v = self.zuni.view();
        let most = v.most as usize;
        let typed = !app.kit.text_of(FIELD).trim().is_empty();
        let ready = typed && !v.busy;
        let send: Cb = Rc::new(|a: &mut App| {
            let text = a.kit.text_of(FIELD);
            if text.trim().is_empty() || a.pages.zuni.view().busy {
                return;
            }
            a.pages.zuni.send(Event::Send { text });
            a.kit.set_text(FIELD, "");
        });
        let cut: Cb = Rc::new(move |a: &mut App| {
            let text = a.kit.text_of(FIELD);
            if text.chars().count() > most {
                a.kit.set_text(FIELD, &text.chars().take(most).collect::<String>());
            }
        });
        let button = ds::icon_button(app, "zuni-send", if ready { ds::Kind::Primary } else { ds::Kind::Secondary }, ds::Size::M, "arrow_up", {
            let send = send.clone();
            move |a| send(a)
        });
        let button = if ready { button } else { button.opacity(0.4).decorative() };
        let room = grid_w - t::SPACE_16 - t::SPACE_10 - ds::Size::M.h() - t::SPACE_8 - t::SPACE_12;
        let (input, spec) = field_line(app, Field { key: FIELD, hint: &v.placeholder, change: Some(cut), submit: Some(send), ..Default::default() },
            ts(t::T_FIELD_TEXT, Font::Sans, t::C_WHITE, 1), w(t::W50), room);
        let mut field = row().key(FIELD).w(grid_w).h(t::S_FIELD_SEARCH).radius(t::R_PILL).bg(w(t::W11)).items_center().pad4(t::SPACE_16, 0., t::SPACE_8, 0.)
            .kid(input.grow().margin(0., 0., t::SPACE_10, 0.))
            .kid(button);
        field.field = Some(spec);
        el().key("zuni-composer").fill_w().h(COMPOSER).pad4(t::SPACE_16, 0., t::SPACE_16, 0.).center().kid(field)
    }
}

/// A message's bubble: the viewer's in the accent, Zuni's on the panel, as wide as its words (up to 80% of the list).
fn bubble(app: &App, said: &str, mine: bool, list_w: f32) -> El {
    let style = ts(t::T_BODY, Font::Sans, if mine { ds::on_accent() } else { t::C_WHITE }, 99);
    let inner = (list_w * 0.8 - t::SPACE_14 * 2.).floor();
    let (mw, mh) = app.kit.g.measure(said, &style, inner);
    let wide = mw.ceil().min(inner) + t::K_FIELD_TEXT_SLACK;
    col().no_shrink().pad4(t::SPACE_14, t::SPACE_10 - 1., t::SPACE_14, t::SPACE_10 + 1.).radius(ds::R_LG).bg(if mine { ds::accent() } else { ds::surface(1) })
        .kid(text(said, style).w(wide.min(inner)).h(mh.ceil()))
}

/// What's left of his asks, over the box, as Claude's usage: the limit ("Hourly") with how much is used at the right,
/// the bar filled that far (its warning colour when nearly out), and when it resets under it.
fn meter(q: &zcore::zuni::Quota, width: f32) -> El {
    let tone = if q.low { t::C_DANGER } else { w(t::W60) };
    let head = row().fill_w().items_center()
        .kid(line(&q.line, t::T_NOTE, Font::Medium, w(t::W80)))
        .kid(el().grow())
        .kid(line(&q.percent, t::T_NOTE, Font::Medium, if q.low { tone } else { w(t::W80) }));
    let fill = (width * q.share).max(if q.share > 0. { 6. } else { 0. });
    let bar = el().w(width).h(6.).radius(3.).bg(w(t::W10)).kid(el().w(fill).h(6.).radius(3.).bg(tone));
    col().w(width).gap(t::SPACE_6).kid(head).kid(bar)
        .maybe(q.resets.as_ref().map(|r| line(r, t::T_NOTE, Font::Sans, w(t::W40))))
}

/// The kept chats, over the chat as the menu opens: each its first question and when, the one showing lit; a pick
/// opens it. None yet: said in the middle, with his mark.
fn chats_list(app: &App, v: &zcore::zuni::View, width: f32, height: f32) -> El {
    let layer = col().key("zuni-chats").w(width).h(height).bg(t::C_RAISED);
    if v.chats.is_empty() {
        return layer.center().gap(t::SPACE_12).pad4(t::SPACE_24, 0., t::SPACE_24, t::SPACE_24)
            .kid(col().size(56., 56.).radius(28.).center().bg(w(t::W07)).kid(icon("history", 24., w(t::W60))))
            .kid(line("No chats yet", t::T_BODY, Font::Medium, t::C_WHITE))
            .kid(text("Your chats with Zun show up here.", centred(ts(t::T_NOTE, Font::Sans, w(t::W50), 2))).w(width - t::SPACE_24 * 2.));
    }
    let mut list = col().w(width).gap(t::SPACE_2).pad4(t::SPACE_12, t::SPACE_4, t::SPACE_12, t::SPACE_16);
    for (i, c) in v.chats.iter().enumerate() {
        let key = format!("zuni-chat-row-{i}");
        let hot = ds::hot(app, &key);
        let open_it = tap(row().key(&key).grow().h(44.).pad4(t::SPACE_12, 0., t::SPACE_4, 0.).items_center().gap(t::SPACE_10)
            .kid(text(c.title.as_str(), ts(t::T_BODY, if c.on { Font::Medium } else { Font::Sans }, t::C_WHITE, 1)).grow())
            // (picked and on its way: a spinner in place of when, till it opens)
            .kid(if c.loading { spinner(t::K_PAGE_FIELD_END, w(t::W60)) } else { line(c.when.as_str(), t::T_NOTE, Font::Sans, w(t::W50)) }), t::PRESS_CHIP, move |a| {
            a.pages.zuni.send(Event::OpenChat { index: i as u32 });   // (no fade of its own: the list going shows it)
        });
        let bin_key = format!("zuni-chat-bin-{i}");
        let bin = if c.asking {
            ds::button(app, &bin_key, ds::Kind::Danger, ds::Size::S, None, "Delete", move |a| a.pages.zuni.send(Event::DeleteChat { index: i as u32 }))
        } else {
            ds::round_button(app, &bin_key, ds::Kind::Ghost, 30., 15., "trash", move |a| a.pages.zuni.send(Event::DeleteChat { index: i as u32 }))
        };
        list = list.kid(row().fill_w().h(44.).radius(ds::R_LG).items_center().pad4(0., 0., t::SPACE_6, 0.)
            .bg(if c.on { w(t::W12) } else if hot { w(t::W07) } else { 0 })
            .kid(open_it).kid(bin));
    }
    layer.kid(col().key("zuni-chats-scroll").fill_w().h(height).no_shrink().scroll_y().kid(list))
}

/// His picture: the mark, dark on the accent disc (as his bubble).
fn zun_face() -> El {
    col().size(FACE, FACE).no_shrink().radius(FACE / 2.).center().bg(t::C_WHITE).kid(icon("zun", FACE * 0.64, t::C_BLACK))
}
