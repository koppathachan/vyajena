//! polaroid-cards: what the author's device does to make a card (change
//! `channels-tab-and-cards`): fetch the link's page once ([`fetch`]), read its
//! title and picture ([`page`]), and draw a plain picture when there is none
//! ([`plain`]). A card is sent, stored and shown as a picture message.
//!
//! Only [`crate::Client::card_from_link`] fetches. Nothing here runs for a
//! received card.

pub mod fetch;
pub mod page;
pub mod plain;

use std::time::Duration;

use protocol::cards::{MAX_CARD_PAGE_BYTES, MAX_CARD_PICTURE_BYTES};
use tokio::time::{Instant, timeout_at};

use fetch::Fetcher;

/// What a link's page offers for a card (polaroid-cards: The link fills in the
/// card). Either may be missing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardDefaults {
    /// The page's title, cut to a card's caption.
    pub caption: Option<String>,
    /// The page's picture as a WebP without metadata.
    pub picture: Option<Vec<u8>>,
}

/// Fetches `link` and its picture with `fetcher`, all within
/// `limit`. A page that cannot be read gives no defaults, and a
/// picture that cannot be read still leaves the title.
pub async fn defaults(fetcher: &Fetcher, link: &str, limit: Duration) -> CardDefaults {
    let deadline = Instant::now() + limit;
    let Ok(url) = url::Url::parse(link) else {
        return CardDefaults::default();
    };
    let page = fetcher.get(url, MAX_CARD_PAGE_BYTES, page::is_complete);
    let Ok(Some(page)) = timeout_at(deadline, page).await else {
        return CardDefaults::default();
    };
    let tags = page::tags(&page.body);
    if page.cut && tags == page::PageTags::default() {
        return CardDefaults::default();
    }
    let mut picture = None;
    if let Some(address) = tags
        .picture
        .and_then(|address| page.url.join(&address).ok())
    {
        let bytes = fetcher.get(address, MAX_CARD_PICTURE_BYTES, |_| false);
        if let Ok(Some(found)) = timeout_at(deadline, bytes).await
            && !found.cut
        {
            picture = tokio::task::spawn_blocking(move || {
                crate::media::encode::encode(&found.body).map(|image| image.webp)
            })
            .await
            .ok()
            .and_then(Result::ok);
        }
    }
    CardDefaults {
        caption: tags.title,
        picture,
    }
}
