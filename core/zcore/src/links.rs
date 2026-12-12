//! The website's addresses, as Netflix gives every page one: a tab (host.invalid/movies), a page (/settings), a title
//! (/title/movie-tt33764258), the player (/watch/series-tt1442437/s9-e21), a manhwa series (/manhwa/solo-leveling-x)
//! and a chapter of it (/manhwa/solo-leveling-x/12). The nav names where it is by them
//! ([`crate::nav::View::address`]) and goes where one says ([`crate::nav::Event::Address`]); the apps have none.

use crate::manhwa::{READER_PAGE, SERIES_PAGE};
use crate::screen::Route;

/// Where an address goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// A tab, by its key ("home", "movies", "manhwa", ...).
    Tab(String),
    /// A page over the tabs.
    Route(Route),
    /// The player, on a title (and an episode of it).
    Watch { show: String, episode: Option<String> },
}

/// Home's address (Netflix's too).
pub const HOME: &str = "/browse";

/// The tabs' keys that have an address of their own (Home's is [`HOME`]).
const TABS: [&str; 5] = ["dramas", "shows", "movies", "anime", "manhwa"];

/// The pages' addresses.
const PAGES: [(&str, Route); 3] = [("search", Route::Search), ("history", Route::History), ("settings", Route::Settings)];

/// A place's address; None for one that has none of its own (a manhwa series, a chapter: the address stays the one
/// under it).
pub fn address(place: &Place) -> Option<String> {
    match place {
        Place::Tab(key) if key == "home" => Some(HOME.into()),
        Place::Tab(key) => TABS.contains(&key.as_str()).then(|| format!("/{key}")),
        Place::Route(Route::Title { id }) => Some(format!("/title/{}", escape(&title_code(id)))),
        Place::Route(Route::Section { key }) => TABS.contains(&key.as_str()).then(|| format!("/{key}")),
        Place::Route(Route::Manhwa) => Some("/manhwa".into()),
        Place::Route(Route::Other { name, arg }) if name == SERIES_PAGE => series_slug(arg).map(|slug| format!("/manhwa/{slug}")),
        Place::Route(Route::Other { name, arg }) if name == READER_PAGE => {
            let (series, number) = arg.rsplit_once("/chapter/")?;
            let slug = series_slug(series)?;
            is_number(number).then(|| format!("/manhwa/{slug}/{number}"))
        }
        Place::Route(route) => PAGES.iter().find(|(_, r)| r == route).map(|(name, _)| format!("/{name}")),
        Place::Watch { show, episode } => Some(match episode {
            Some(e) => format!("/watch/{}/{}", escape(&title_code(show)), escape(&episode_code(show, e))),
            None => format!("/watch/{}", escape(&title_code(show))),
        }),
    }
}

/// Where an address goes (its query and fragment aside); None for one that isn't the app's.
pub fn place(path: &str) -> Option<Place> {
    let path = path.split(['?', '#']).next().unwrap_or_default().trim_end_matches('/');
    let parts: Vec<String> = path.split('/').skip(1).map(unescape).collect();
    match parts.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] | [""] | ["browse"] => Some(Place::Tab("home".into())),
        [tab] if TABS.contains(tab) => Some(Place::Tab((*tab).into())),
        [page] => PAGES.iter().find(|(name, _)| name == page).map(|(_, r)| Place::Route(r.clone())),
        ["title", code] if !code.is_empty() => Some(Place::Route(Route::Title { id: title_id(code) })),
        ["manhwa", slug] if is_slug(slug) => Some(Place::Route(Route::Other { name: SERIES_PAGE.into(), arg: format!("/comics/{slug}") })),
        ["manhwa", slug, number] if is_slug(slug) && is_number(number) => {
            Some(Place::Route(Route::Other { name: READER_PAGE.into(), arg: format!("/comics/{slug}/chapter/{number}") }))
        }
        ["watch", code] if !code.is_empty() => Some(Place::Watch { show: title_id(code), episode: None }),
        ["watch", code, episode] if !code.is_empty() && !episode.is_empty() => {
            let show = title_id(code);
            Some(Place::Watch { episode: Some(episode_id(&show, episode)), show })
        }
        _ => None,
    }
}

/// Every path the website answers with the app (the server's list, so a link opened cold loads it).
pub fn app_path(path: &str) -> bool {
    place(path).is_some()
}

/// A series' name in its path ("/comics/solo-leveling-x"), as Asura's are: letters, digits, - and _.
fn series_slug(path: &str) -> Option<&str> {
    path.strip_prefix("/comics/").filter(|slug| is_slug(slug))
}

fn is_slug(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A chapter's number: "12", "12.5".
fn is_number(text: &str) -> bool {
    let mut parts = text.splitn(2, '.');
    let whole = parts.next().unwrap_or_default();
    !whole.is_empty() && whole.bytes().all(|b| b.is_ascii_digit()) && parts.next().is_none_or(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()))
}

/// A title's id as its address has it: a film's or a series' without "cinema-" ("movie-tt33764258").
fn title_code(id: &str) -> String {
    id.strip_prefix("cinema-").filter(|rest| rest.starts_with("movie-") || rest.starts_with("series-")).unwrap_or(id).into()
}

fn title_id(code: &str) -> String {
    if code.starts_with("movie-") || code.starts_with("series-") { format!("cinema-{code}") } else { code.into() }
}

/// What an episode's id starts with, as its title's: a series' "cinema-tt1442437-" (its episodes are
/// "cinema-tt1442437-s9-e21"), else the title's own source ("anime-", "yt-").
fn episode_prefix(show: &str) -> Option<String> {
    if let Some(imdb) = show.strip_prefix("cinema-series-") {
        return Some(format!("cinema-{imdb}-"));
    }
    show.find('-').map(|i| show[..=i].to_string())
}

/// An episode's id without what its title's already say ("s9-e21"); one that doesn't start so is kept whole, marked "~".
fn episode_code(show: &str, episode: &str) -> String {
    match episode_prefix(show).and_then(|p| episode.strip_prefix(p.as_str()).map(String::from)) {
        Some(rest) if !rest.is_empty() => rest,
        _ => format!("~{episode}"),
    }
}

fn episode_id(show: &str, code: &str) -> String {
    match code.strip_prefix('~') {
        Some(whole) => whole.into(),
        None => format!("{}{code}", episode_prefix(show).unwrap_or_default()),
    }
}

/// Anything but letters, digits and -._~ as %XX.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |at: usize| bytes.get(at).and_then(|c| (*c as char).to_digit(16));
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (b, _, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there_and_back(place: Place, address_: &str) {
        assert_eq!(address(&place).as_deref(), Some(address_));
        assert_eq!(super::place(address_), Some(place));
    }

    #[test]
    fn every_place_has_a_short_address_that_goes_back_to_it() {
        there_and_back(Place::Tab("home".into()), "/browse");
        there_and_back(Place::Tab("movies".into()), "/movies");
        there_and_back(Place::Route(Route::Settings), "/settings");
        there_and_back(Place::Route(Route::Search), "/search");
        there_and_back(Place::Route(Route::Title { id: "cinema-movie-tt33764258".into() }), "/title/movie-tt33764258");
        there_and_back(Place::Route(Route::Title { id: "cinema-series-tt1442437".into() }), "/title/series-tt1442437");
        there_and_back(Place::Route(Route::Title { id: "anime-frieren".into() }), "/title/anime-frieren");
        there_and_back(Place::Route(Route::Title { id: "yt-0123456789ab".into() }), "/title/yt-0123456789ab");
        there_and_back(Place::Watch { show: "cinema-movie-tt33764258".into(), episode: None }, "/watch/movie-tt33764258");
        there_and_back(
            Place::Watch { show: "cinema-series-tt1442437".into(), episode: Some("cinema-tt1442437-s9-e21".into()) },
            "/watch/series-tt1442437/s9-e21",
        );
        there_and_back(Place::Watch { show: "anime-frieren".into(), episode: Some("anime-frieren-1".into()) }, "/watch/anime-frieren/frieren-1");
        there_and_back(Place::Watch { show: "yt-0123456789ab".into(), episode: Some("yt-dQw4w9WgXcQ".into()) }, "/watch/yt-0123456789ab/dQw4w9WgXcQ");
        // (an episode that doesn't start as its title's ids do: kept whole)
        there_and_back(Place::Watch { show: "anime-a".into(), episode: Some("other-1".into()) }, "/watch/anime-a/~other-1");
        there_and_back(Place::Route(Route::Other { name: SERIES_PAGE.into(), arg: "/comics/solo-leveling-1a2b".into() }), "/manhwa/solo-leveling-1a2b");
        there_and_back(Place::Route(Route::Other { name: READER_PAGE.into(), arg: "/comics/solo-leveling-1a2b/chapter/12.5".into() }), "/manhwa/solo-leveling-1a2b/12.5");
        there_and_back(Place::Tab("manhwa".into()), "/manhwa");
        // (an odd character survives the trip)
        there_and_back(Place::Route(Route::Title { id: "anime-a b/c".into() }), "/title/anime-a%20b%2Fc");
    }

    #[test]
    fn the_rest_of_an_address_doesnt_matter_and_strangers_go_nowhere() {
        assert_eq!(place("/"), Some(Place::Tab("home".into())));
        assert_eq!(place("/movies/"), Some(Place::Tab("movies".into())));
        assert_eq!(place("/title/movie-tt1?from=share#x"), Some(Place::Route(Route::Title { id: "cinema-movie-tt1".into() })));
        for stranger in ["/admin", "/login", "/title", "/title/", "/watch", "/api/titles", "/w/zweb.js", "/movies/x", "/manhwa/a.b", "/manhwa/a/1x", "/manhwa/a/1.", "/manhwa/a/1/2"] {
            assert_eq!(place(stranger), None, "{stranger}");
        }
        // (pages without one of their own: the address stays the one under them)
        assert_eq!(address(&Place::Route(Route::Other { name: "manhwa-series".into(), arg: "s".into() })), None);
        assert_eq!(address(&Place::Route(Route::Other { name: "other".into(), arg: "/comics/a".into() })), None);
        assert_eq!(address(&Place::Route(Route::Downloads)), None);
    }
}
