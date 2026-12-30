//! The readable text of a mail (#1480). Replies are stored this way, so that
//! the classifier reads sentences and a confirmation link stays in one piece.

use crate::email::parse::{from_hex, header_value, read_header};
use base64::Engine;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};

/// Multipart bodies nested deeper than this are left out.
const MAX_DEPTH: usize = 8;

/// Takes base64 without its padding, also when the fetch limit cut it off.
const CUT_BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::RequireNone)
        .with_decode_allow_trailing_bits(true),
);

/// Windows-1252 for 0x80 to 0x9F; every other byte is its own code point.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// Where ISO-8859-15 differs from ISO-8859-1.
const LATIN_9: [(u8, char); 8] = [
    (0xa4, '€'),
    (0xa6, 'Š'),
    (0xa8, 'š'),
    (0xb4, 'Ž'),
    (0xb8, 'ž'),
    (0xbc, 'Œ'),
    (0xbd, 'œ'),
    (0xbe, 'Ÿ'),
];

const ENTITIES: [(&str, &str); 30] = [
    ("amp", "&"),
    ("lt", "<"),
    ("gt", ">"),
    ("quot", "\""),
    ("apos", "'"),
    ("nbsp", " "),
    ("auml", "ä"),
    ("ouml", "ö"),
    ("uuml", "ü"),
    ("Auml", "Ä"),
    ("Ouml", "Ö"),
    ("Uuml", "Ü"),
    ("szlig", "ß"),
    ("eacute", "é"),
    ("egrave", "è"),
    ("agrave", "à"),
    ("ccedil", "ç"),
    ("euro", "€"),
    ("sect", "§"),
    ("copy", "©"),
    ("reg", "®"),
    ("middot", "·"),
    ("bull", "•"),
    ("hellip", "…"),
    ("ndash", "–"),
    ("mdash", "—"),
    ("lsquo", "‘"),
    ("rsquo", "’"),
    ("ldquo", "“"),
    ("rdquo", "”"),
];

struct Found {
    text: String,
    html: bool,
}

/// The plain-text part of a mail, or its HTML part reduced to text and links.
/// Attachments are left out. A body that the fetch limit cut off gives the
/// text up to there.
pub fn readable_text(header: &[u8], body: &[u8]) -> String {
    let text = entity_text(header, body, 0).map_or_else(String::new, |found| found.text);
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() && (out.is_empty() || out.ends_with("\n\n")) {
            continue;
        }
        out.extend(line.chars().filter(|c| *c == '\t' || !c.is_control()));
        out.push('\n');
    }
    out.truncate(out.trim_end().len());
    out
}

/// The header fields. A line that is none does not hide the others: they may
/// say that the part is an attachment.
fn header_fields(header: &[u8]) -> Vec<(String, String)> {
    read_header(header).unwrap_or_else(|_| {
        let folded = |line: &&[u8]| line.starts_with(b" ") || line.starts_with(b"\t");
        let kept: Vec<&[u8]> = header
            .split_inclusive(|byte| *byte == b'\n')
            .skip_while(folded)
            .filter(|line| folded(line) || line.contains(&b':'))
            .collect();
        read_header(&kept.concat()).unwrap_or_default()
    })
}

fn entity_text(header: &[u8], body: &[u8], depth: usize) -> Option<Found> {
    let fields = header_fields(header);
    let field = |name| header_value(&fields, name).unwrap_or_default();
    let lowered = |value: &str| value.trim().to_ascii_lowercase();
    if lowered(field("Content-Disposition")).starts_with("attachment") {
        return None;
    }
    let (kind, parameters) = field("Content-Type")
        .split_once(';')
        .unwrap_or((field("Content-Type"), ""));
    let kind = lowered(kind);

    if let Some(subtype) = kind.strip_prefix("multipart/") {
        let parts = parts(body, &parameter(parameters, "boundary").unwrap_or_default());
        if !parts.is_empty() {
            if depth == MAX_DEPTH {
                return None;
            }
            let found = parts.into_iter().filter_map(|part| {
                let (header, body) = split_entity(part);
                entity_text(header, body, depth + 1)
            });
            let found = found.filter(|part| !part.text.trim().is_empty()).collect();
            return if subtype == "alternative" {
                best_alternative(found)
            } else {
                joined(found)
            };
        }
    }
    let html = kind == "text/html";
    // Without a usable type the body counts as plain text. The status part of a
    // bounce names the error that marks it as permanent.
    if kind.contains('/')
        && !html
        && !kind.starts_with("multipart/")
        && !matches!(kind.as_str(), "text/plain" | "message/delivery-status")
    {
        return None;
    }
    let content = match lowered(field("Content-Transfer-Encoding")).as_str() {
        "base64" => decode_base64(body),
        "quoted-printable" => decode_quoted_printable(body),
        _ => body.to_vec(),
    };
    let charset = lowered(&parameter(parameters, "charset").unwrap_or_default());
    let text = decode_charset(&charset, &content);
    Some(Found {
        text: if html { html_to_text(&text) } else { text },
        html,
    })
}

/// The parts of `multipart/alternative` say the same. HTML is taken only if
/// there is no plain text, or if the plain text lost the links.
fn best_alternative(mut found: Vec<Found>) -> Option<Found> {
    let plain = found.iter().position(|part| !part.html);
    let html = found.iter().position(|part| part.html);
    let has_link = |index: usize| found[index].text.contains("https://");
    let best = match (plain, html) {
        (Some(plain), Some(html)) if !has_link(plain) && has_link(html) => html,
        (Some(plain), _) => plain,
        (None, html) => html?,
    };
    Some(found.swap_remove(best))
}

fn joined(found: Vec<Found>) -> Option<Found> {
    let html = found.iter().all(|part| part.html);
    let texts: Vec<String> = found.into_iter().map(|part| part.text).collect();
    (!texts.is_empty()).then(|| Found {
        text: texts.join("\n\n"),
        html,
    })
}

/// The value of one header parameter, without its quotes.
fn parameter(parameters: &str, name: &str) -> Option<String> {
    let mut rest = parameters;
    while !rest.is_empty() {
        let (key, value) = rest.split_once('=')?;
        let value = value.trim_start();
        let (value, after) = match value.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').unwrap_or((quoted, "")),
            None => value.split_once(';').unwrap_or((value, "")),
        };
        if key
            .trim_matches([';', ' ', '\t'])
            .eq_ignore_ascii_case(name)
        {
            return Some(value.trim().to_owned());
        }
        rest = after;
    }
    None
}

fn parts<'a>(body: &'a [u8], boundary: &str) -> Vec<&'a [u8]> {
    let mut parts = Vec::new();
    if boundary.is_empty() {
        return parts;
    }
    let delimiter = format!("--{boundary}");
    let mut start = None;
    let mut position = 0;
    for line in body.split_inclusive(|byte| *byte == b'\n') {
        let next = position + line.len();
        let ending = line.trim_ascii_end().strip_prefix(delimiter.as_bytes());
        if let Some(ending @ (b"" | b"--")) = ending {
            parts.extend(start.map(|start| &body[start..position]));
            start = ending.is_empty().then_some(next);
            if start.is_none() {
                return parts;
            }
        }
        position = next;
    }
    parts.extend(start.map(|start| &body[start..]));
    parts
}

fn split_entity(part: &[u8]) -> (&[u8], &[u8]) {
    let mut position = 0;
    for line in part.split_inclusive(|byte| *byte == b'\n') {
        let next = position + line.len();
        if line.trim_ascii().is_empty() {
            return (&part[..position], &part[next..]);
        }
        position = next;
    }
    (part, b"")
}

fn decode_base64(body: &[u8]) -> Vec<u8> {
    let mut digits: Vec<u8> = body
        .iter()
        .copied()
        .filter(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/'))
        .collect();
    if digits.len() % 4 == 1 {
        digits.pop();
    }
    CUT_BASE64.decode(digits).unwrap_or_default()
}

fn decode_quoted_printable(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len());
    let mut rest = body;
    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        if byte != b'=' {
            out.push(byte);
            continue;
        }
        let blanks = after.iter().take_while(|b| matches!(b, b' ' | b'\t'));
        match &after[blanks.count()..] {
            [b'\r', b'\n', next @ ..] | [b'\n', next @ ..] | next @ [] => rest = next,
            _ => match after {
                [high, low, next @ ..]
                    if let (Some(high), Some(low)) = (from_hex(*high), from_hex(*low)) =>
                {
                    out.push(high << 4 | low);
                    rest = next;
                }
                _ => out.push(byte),
            },
        }
    }
    out
}

// ponytail: covers UTF-8 and the Western European single-byte charsets. Take
// encoding_rs if brokers that write in another charset get into the registry.
fn decode_charset(charset: &str, bytes: &[u8]) -> String {
    let single_byte = matches!(
        charset,
        "iso-8859-1" | "iso-8859-15" | "latin1" | "windows-1252"
    );
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        // Only the last character is cut off. In a text declared as single-byte
        // that holds no other UTF-8, it is a character of its own.
        Err(error)
            if error.error_len().is_none()
                && !(single_byte && bytes[..error.valid_up_to()].is_ascii()) =>
        {
            String::from_utf8_lossy(&bytes[..error.valid_up_to()]).into_owned()
        }
        Err(_) if single_byte || matches!(charset, "" | "us-ascii") => bytes
            .iter()
            .map(|byte| {
                let latin_9 = LATIN_9
                    .iter()
                    .find(|(code, _)| charset == "iso-8859-15" && code == byte);
                match (latin_9, byte) {
                    (Some((_, character)), _) => *character,
                    (_, 0x80..=0x9f) => WINDOWS_1252[usize::from(byte - 0x80)],
                    _ => char::from(*byte),
                }
            })
            .collect(),
        Err(_) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn html_to_text(html: &str) -> String {
    let lowered = html.to_ascii_lowercase();
    let mut out = String::new();
    let mut href = None;
    let mut position = 0;
    while let Some(open) = html[position..].find('<').map(|at| position + at) {
        push_html_text(&mut out, &html[position..open]);
        let inside = &html[open + 1..];
        if inside.starts_with("!--") {
            position = inside.find("-->").map_or(html.len(), |end| open + end + 4);
            continue;
        }
        if !inside.starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c)) {
            out.push('<');
            position = open + 1;
            continue;
        }
        let Some(close) = tag_end(inside).map(|end| open + 1 + end) else {
            return out;
        };
        position = close + 1;
        let tag = &lowered[open + 1..close];
        let name_end = tag
            .char_indices()
            .find(|(index, c)| !(c.is_ascii_alphanumeric() || *index == 0 && *c == '/'))
            .map_or(tag.len(), |(index, _)| index);
        match &tag[..name_end] {
            name @ ("head" | "script" | "style" | "title") => {
                position = lowered[position..]
                    .find(&format!("</{name}"))
                    .map_or(html.len(), |end| position + end);
            }
            "a" => href = link_target(&html[open + 1 + name_end..close]),
            "/a" => {
                if let Some(link) = href.take()
                    && !out.ends_with(&link)
                {
                    out.push_str(&format!(" <{link}>"));
                }
            }
            "td" | "th" => push_html_text(&mut out, " "),
            "br" | "p" | "/p" | "div" | "/div" | "tr" | "/tr" | "li" | "/li" | "/ul" | "/ol"
            | "h1" | "/h1" | "h2" | "/h2" | "h3" | "/h3" | "h4" | "/h4" | "/table"
            | "blockquote" | "hr" => {
                out.truncate(out.trim_end_matches(' ').len());
                out.push('\n');
            }
            _ => {}
        }
    }
    push_html_text(&mut out, &html[position..]);
    out
}

/// The end of a tag; a `>` inside a quoted attribute does not count.
fn tag_end(inside: &str) -> Option<usize> {
    let mut quote = None;
    inside
        .char_indices()
        .find(|(_, c)| {
            match quote {
                Some(open) if open == *c => quote = None,
                Some(_) => {}
                None if matches!(c, '"' | '\'') => quote = Some(*c),
                None => return *c == '>',
            }
            false
        })
        .map(|(index, _)| index)
}

/// The web address of an `<a>` tag, if it has one.
fn link_target(attributes: &str) -> Option<String> {
    let start = attributes.to_ascii_lowercase().find("href")? + "href".len();
    let value = attributes[start..].trim_start().strip_prefix('=')?;
    let value = value.trim_start();
    let value = match value.chars().next()? {
        quote @ ('"' | '\'') => value[1..].split(quote).next()?,
        _ => value.split_ascii_whitespace().next()?,
    };
    let link = decode_entities(value.trim());
    ((link.starts_with("https://") || link.starts_with("http://"))
        && !link.contains(|c: char| c.is_whitespace() || c.is_control() || "<>".contains(c)))
    .then_some(link)
}

/// Appends text between two tags: entities decoded, white space collapsed, the
/// invisible filler of newsletters dropped.
fn push_html_text(out: &mut String, text: &str) {
    for character in decode_entities(text).chars() {
        if character.is_whitespace() {
            if !out.is_empty() && !out.ends_with([' ', '\n']) {
                out.push(' ');
            }
        } else if !matches!(
            character,
            '\u{ad}' | '\u{34f}' | '\u{200b}'..='\u{200d}' | '\u{feff}'
        ) {
            out.push(character);
        }
    }
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start + 1..];
        let decoded = rest
            .bytes()
            .take(12)
            .position(|byte| byte == b';')
            .and_then(|end| entity(&rest[..end]).map(|value| (value, end)));
        match decoded {
            Some((value, end)) => {
                out.push_str(&value);
                rest = &rest[end + 1..];
            }
            None => out.push('&'),
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<String> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => number.parse(),
        };
        return char::from_u32(code.ok()?).map(String::from);
    }
    ENTITIES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, value)| (*value).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::confirmation::extract_confirmation_links;

    fn read(mail: &str) -> String {
        let mail = mail.replace('\n', "\r\n");
        let (header, body) = split_entity(mail.as_bytes());
        readable_text(header, body)
    }

    const ISSUE_1480: &str = "\
Content-Type: multipart/alternative; charset=utf-8;
 boundary=\"b1\"

preamble
--b1
Content-Type: text/plain; charset=utf-8
Content-Transfer-Encoding: quoted-printable

Wir haben Ihre Anfrage erhalten und l=C3=B6schen Ihre Daten. Best=C3=A4tigung:
https://acxiom.com/confirm?token=3Dabcdefghijklmnopqrstuvwxyz01234=
56789

--b1
Content-Type: text/html; charset=utf-8

<p>HTML</p>
--b1--
epilogue
";

    #[test]
    fn a_multipart_reply_becomes_its_decoded_plain_text() {
        let text = read(ISSUE_1480);
        assert_eq!(
            text,
            "Wir haben Ihre Anfrage erhalten und löschen Ihre Daten. Bestätigung:\n\
             https://acxiom.com/confirm?token=abcdefghijklmnopqrstuvwxyz0123456789"
        );
        assert_eq!(extract_confirmation_links(&text).len(), 1);
    }

    #[test]
    fn an_html_reply_becomes_its_text_and_links() {
        let text = read(
            "Content-Type: text/html; charset=\"utf-8\"\n\n\
             <html><head><title>T</title><style>p > a { color: red }</style></head><body>\n\
             <!-- hidden > --><p>Sehr geehrte Damen &amp; Herren,</p>\n\
             <p>bitte best&auml;tigen\n  Sie: <A title=\"a > b\" HREF='https://acxiom.com/c?a=1&amp;b=2'>hier</a>.<br>\
             5 < 6 &#8211; &unknown; <a href=\"mailto:x@y.example\">Mail</a></p>\
             <a href=https://acxiom.com/d>https://acxiom.com/d</a></body></html>",
        );
        assert_eq!(
            text,
            "Sehr geehrte Damen & Herren,\n\n\
             bitte bestätigen Sie: hier <https://acxiom.com/c?a=1&b=2>.\n\
             5 < 6 – &unknown; Mail\nhttps://acxiom.com/d"
        );
        assert_eq!(
            extract_confirmation_links(&text),
            ["https://acxiom.com/d", "https://acxiom.com/c?a=1&b=2"]
        );
    }

    #[test]
    fn html_wins_only_when_the_plain_text_lost_the_links() {
        let mail = |plain: &str| {
            read(&format!(
                "Content-Type: multipart/alternative; boundary=x\n\n--x\n\n{plain}\n--x\n\
                 Content-Type: text/html\n\n<a href=\"https://acxiom.com/c\">Open</a>\n--x--\n"
            ))
        };
        assert_eq!(mail("No HTML mail reader?"), "Open <https://acxiom.com/c>");
        assert_eq!(mail("See https://acxiom.com/p"), "See https://acxiom.com/p");
        assert_eq!(mail(""), "Open <https://acxiom.com/c>");
    }

    #[test]
    fn nested_parts_are_read_and_attachments_are_not() {
        let text = read(
            "Content-Type: multipart/mixed; boundary=out\n\n--out\n\
             Content-Type: multipart/related; boundary=\"in\"\n\n--in\n\
             Content-Type: text/plain; charset=iso-8859-1\nContent-Transfer-Encoding: BASE64\n\n\
             R3L832Ug\ngKAxMA==\n--in--\n--out\n\
             Content-Type: text/plain; name=a.txt\nContent-Disposition: Attachment; filename=a.txt\n\nsecret\n\
             --out\nContent-Type: application/pdf\n\n%PDF\n--out\n\nSecond part\n--out--\n",
        );
        assert_eq!(text, "Grüße €\u{a0}10\n\nSecond part");
    }

    #[test]
    fn a_cut_or_broken_mail_keeps_the_text_before_the_cut() {
        for (encoding, body, expected) in [
            ("base64", "SGFsbG8gV2Vsd", "Hallo Wel"),
            ("quoted-printable", "Gr=C3=BC=C3", "Grü"),
            ("quoted-printable", "50 =ZZ = 7=", "50 =ZZ = 7"),
            ("8bit", "plain", "plain"),
        ] {
            let mail = format!(
                "Content-Type: multipart/mixed; boundary=x\n\n--x\n\
                 Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: {encoding}\n\n{body}"
            );
            assert_eq!(read(&mail), expected, "{encoding} {body}");
        }
        assert_eq!(
            read("Content-Type: multipart/mixed\n\nno boundary"),
            "no boundary"
        );
        assert_eq!(read("Content-Type: image/png\n\nx"), "");
        assert_eq!(
            readable_text(b"", b"  \x07plain\r\n\r\n\r\n\r\nmail\r\n"),
            "  plain\n\nmail"
        );
        assert_eq!(readable_text(b"", b"caf\xe9 \x96 5"), "café – 5");
        let nested = |depth: usize| {
            let part = |i| format!("Content-Type: multipart/mixed; boundary=b{i}-\n\n--b{i}-\n");
            read(&((0..depth).map(part).collect::<String>() + "\ninner"))
        };
        assert_eq!((nested(8), nested(40)), ("inner".to_owned(), String::new()));
    }

    #[test]
    fn a_broken_header_line_does_not_turn_an_attachment_into_text() {
        let text = read(
            "Content-Type: multipart/mixed; boundary=x\n\n--x\n\nLetter\n--x\n\
             Content-Disposition: attachment;\n filename=a.txt\nbroken line\n\nsecret\n--x\n\
             broken line\nContent-Type: text/plain\n\nPostscript\n--x--\n",
        );
        assert_eq!(text, "Letter\n\nPostscript");
    }

    #[test]
    fn a_declared_single_byte_text_keeps_its_last_character() {
        let latin = b"Content-Type: text/plain; charset=ISO-8859-1\r\n";
        assert_eq!(readable_text(latin, b"caf\xe9"), "café");
        assert_eq!(readable_text(latin, b"5 \xa4"), "5 ¤");
        let latin_9 = b"Content-Type: text/plain; charset=ISO-8859-15\r\n";
        assert_eq!(readable_text(latin_9, b"5 \xa4, \xbduvre"), "5 €, œuvre");
        // Mislabelled UTF-8 that the fetch limit cut off.
        assert_eq!(readable_text(latin, b"Gr\xc3\xbc\xc3"), "Grü");
    }

    #[test]
    fn a_bounce_keeps_the_status_that_makes_it_permanent() {
        let text = read(
            "Content-Type: multipart/report; report-type=delivery-status; boundary=x\n\n--x\n\n\
             The mail could not be delivered.\n--x\nContent-Type: message/delivery-status\n\n\
             Final-Recipient: rfc822; privacy@broker.example\nAction: failed\nStatus: 5.1.1\n--x\n\
             Content-Type: message/rfc822\n\nSubject: Data Deletion Request\n\nmy address\n--x--\n",
        );
        assert!(
            text.contains("Status: 5.1.1") && !text.contains("my address"),
            "{text}"
        );
        assert!(crate::triage_service::is_permanent_bounce(
            "Undelivered Mail Returned to Sender",
            &text
        ));
    }
}
