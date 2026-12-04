//! Zuni, the assistant (`zcore::zuni`), as Kotlin sees it.

use crate::screens::CoreRoot;
use std::sync::Arc;
use zcore::model::Item as CoreItem;
use zcore::root::{ScreenId, Turn};
use zcore::screen::Clock as CoreClock;
use zcore::screen::Route as CoreRoute;
use zcore::screen::Screen;
use zcore::zuni::{ChatRow as ZuniChatRow, Event as ZuniEvent, Message as ZuniMessage, PageLink as ZuniPage, Quota as ZuniQuota, View as ZuniView};

#[uniffi::remote(Enum)]
pub enum ZuniEvent {
    Opened,
    Send { text: String },
    Retry,
    OpenTitle { message: u32, card: u32 },
    OpenPage { message: u32 },
    Clear,
    Chats { open: bool },
    OpenChat { index: u32 },
    DeleteChat { index: u32 },
    Profile,
}

#[uniffi::remote(Record)]
pub struct ZuniView {
    pub name: String,
    pub tag: String,
    pub hello: String,
    pub messages: Vec<ZuniMessage>,
    pub starters: Vec<String>,
    pub busy: bool,
    pub thinking: String,
    pub error: Option<String>,
    pub retry: String,
    pub placeholder: String,
    pub clear: Option<String>,
    pub quota: Option<ZuniQuota>,
    pub chats: Vec<ZuniChatRow>,
    pub chats_open: bool,
    pub chats_title: String,
    pub chat: Option<String>,
    pub loaded: u32,
    pub loading: bool,
    pub typing: bool,
    pub most: u32,
}

#[uniffi::remote(Record)]
pub struct ZuniMessage {
    pub mine: bool,
    pub text: String,
    pub cards: Vec<CoreItem>,
    pub page: Option<ZuniPage>,
}

#[uniffi::remote(Record)]
pub struct ZuniQuota {
    pub left: u32,
    pub of: u32,
    pub share: f32,
    pub percent: String,
    pub line: String,
    pub resets: Option<String>,
    pub low: bool,
}

#[uniffi::remote(Record)]
pub struct ZuniChatRow {
    pub title: String,
    pub when: String,
    pub on: bool,
    pub asking: bool,
    pub loading: bool,
}

#[uniffi::remote(Record)]
pub struct ZuniPage {
    pub label: String,
    pub route: CoreRoute,
}

/// The sheet Zuni's bubble opens (`zcore::nav::ZUNI`).
#[uniffi::export]
pub fn zuni_sheet() -> String {
    zcore::nav::ZUNI.into()
}

screen!(
    /// Zuni: the chat, its answers' cards and the pages it names.
    ZuniScreen(zcore::zuni::Zuni),
    ZuniEvent,
    ZuniView
);
