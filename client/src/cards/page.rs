//! polaroid-cards: The link fills in the card. Reads a page's title and picture
//! from its `<meta>` tags (Open Graph, then Twitter), with `<title>` as the
//! last choice for the title. It is a scanner for these tags, not an HTML
//! parser: anything it does not understand gives nothing.

use protocol::cards::MAX_CARD_CAPTION_CHARS;

/// The title and picture a page names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageTags {
    /// The title: one line, cut to a card's caption.
    pub title: Option<String>,
    /// The picture's address as written, which may be relative.
    pub picture: Option<String>,
}

#[derive(Default)]
struct Found {
    og_title: Option<String>,
    other_title: Option<String>,
    page_title: Option<String>,
    og_picture: Option<String>,
    other_picture: Option<String>,
}

/// Whether `page` so far has the tags that need no later part of it.
pub fn is_complete(page: &[u8]) -> bool {
    let found = scan(page);
    found.og_title.is_some() && found.og_picture.is_some()
}

/// The title and picture `page` names.
pub fn tags(page: &[u8]) -> PageTags {
    let found = scan(page);
    PageTags {
        title: found.og_title.or(found.other_title).or(found.page_title),
        picture: found.og_picture.or(found.other_picture),
    }
}

fn scan(page: &[u8]) -> Found {
    let mut found = Found::default();
    let mut rest = page;
    while let Some(start) = rest.iter().position(|b| *b == b'<') {
        rest = rest.get(start + 1..).unwrap_or_default();
        if let Some(comment) = rest.strip_prefix(b"!--") {
            rest = after(comment, b"-->");
        } else if is_tag(rest, b"script") {
            rest = after(rest, b"</script");
        } else if is_tag(rest, b"style") {
            rest = after(rest, b"</style");
        } else if is_tag(rest, b"title") {
            let text = after(rest, b">");
            if let Some(end) = find(text, b"</title")
                && found.page_title.is_none()
            {
                found.page_title = text.get(..end).and_then(caption);
            }
        } else if is_tag(rest, b"meta") {
            let (attributes, next) = attributes(rest.get(4..).unwrap_or_default());
            rest = next;
            meta(&mut found, &attributes);
        }
    }
    found
}

fn meta(found: &mut Found, attributes: &[(String, &[u8])]) {
    let value = |names: &[&str]| {
        attributes
            .iter()
            .find(|(name, _)| names.contains(&name.as_str()))
            .map(|(_, value)| *value)
    };
    let (Some(key), Some(content)) = (value(&["property", "name"]), value(&["content"])) else {
        return;
    };
    let slot = match key.to_ascii_lowercase().as_slice() {
        b"og:title" => &mut found.og_title,
        b"twitter:title" => &mut found.other_title,
        b"og:image" | b"og:image:url" | b"og:image:secure_url" => &mut found.og_picture,
        b"twitter:image" | b"twitter:image:src" => &mut found.other_picture,
        _ => return,
    };
    if slot.is_none() {
        *slot = if key.to_ascii_lowercase().ends_with(b"title") {
            caption(content)
        } else {
            std::str::from_utf8(content)
                .ok()
                .map(|address| unescape(address).trim().to_owned())
                .filter(|address| !address.is_empty())
        };
    }
}

/// Whether `rest`, just after a `<`, opens the tag `name`.
fn is_tag(rest: &[u8], name: &[u8]) -> bool {
    rest.get(..name.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(name))
        && rest
            .get(name.len())
            .is_some_and(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'))
}

fn find(text: &[u8], needle: &[u8]) -> Option<usize> {
    text.windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
}

/// What follows the first `needle` in `text`; nothing if it is not there yet.
fn after<'a>(text: &'a [u8], needle: &[u8]) -> &'a [u8] {
    find(text, needle)
        .and_then(|at| text.get(at + needle.len()..))
        .unwrap_or_default()
}

/// The attributes of a tag (names in lower case, values as written) from just
/// after its name, and what follows the tag. A tag that does not end has none.
fn attributes(mut rest: &[u8]) -> (Vec<(String, &[u8])>, &[u8]) {
    let mut out = Vec::new();
    loop {
        rest = skip(rest, |b| b.is_ascii_whitespace() || b == b'/');
        match rest.first() {
            None => return (Vec::new(), &[]),
            Some(b'>') => return (out, rest),
            Some(_) => {}
        }
        let (name, next) = split(rest, |b| {
            b.is_ascii_whitespace() || matches!(b, b'=' | b'>' | b'/')
        });
        let name = String::from_utf8_lossy(name).to_ascii_lowercase();
        let after_name = skip(next, |b| b.is_ascii_whitespace());
        let Some(after_equals) = after_name.strip_prefix(b"=") else {
            // A stray `=` never reaches here; a bare name has no value.
            rest = next;
            continue;
        };
        let raw = skip(after_equals, |b| b.is_ascii_whitespace());
        let (value, next) = match raw.first() {
            Some(quote @ (b'"' | b'\'')) => {
                let quote = *quote;
                let (value, next) = split(raw.get(1..).unwrap_or_default(), |b| b == quote);
                if next.is_empty() {
                    return (Vec::new(), &[]);
                }
                (value, next.get(1..).unwrap_or_default())
            }
            _ => split(raw, |b| b.is_ascii_whitespace() || b == b'>'),
        };
        out.push((name, value));
        rest = next;
    }
}

fn split(text: &[u8], stop: impl Fn(u8) -> bool) -> (&[u8], &[u8]) {
    let end = text.iter().position(|b| stop(*b)).unwrap_or(text.len());
    text.split_at(end)
}

fn skip(text: &[u8], drop: impl Fn(u8) -> bool) -> &[u8] {
    split(text, |b| !drop(b)).1
}

/// `raw` as a card's caption: entities decoded, one line, at most
/// [`MAX_CARD_CAPTION_CHARS`]. `None` if it is empty or not UTF-8.
fn caption(raw: &[u8]) -> Option<String> {
    let text = unescape(std::str::from_utf8(raw).ok()?);
    let line = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if line.chars().count() <= MAX_CARD_CAPTION_CHARS {
        return Some(line).filter(|line| !line.is_empty());
    }
    let cut: String = line.chars().take(MAX_CARD_CAPTION_CHARS - 1).collect();
    Some(format!("{}…", cut.trim_end()))
}

/// The longest entity name or number between `&` and `;` that is decoded.
const MAX_ENTITY_BYTES: usize = 8;

/// `text` with the numeric and the common named HTML entities decoded.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        let (before, entity) = rest.split_at(at);
        out.push_str(before);
        let decoded = entity
            .find(';')
            .filter(|end| *end <= MAX_ENTITY_BYTES + 1)
            .and_then(|end| Some((decode_entity(entity.get(1..end)?)?, entity.get(end + 1..)?)));
        match decoded {
            Some((c, next)) => {
                out.push(c);
                rest = next;
            }
            None => {
                out.push('&');
                rest = entity.get(1..).unwrap_or_default();
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => number.parse(),
        };
        return code.ok().and_then(char::from_u32);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "middot" => '·',
        "bull" => '•',
        _ => return None,
    })
}
