use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

use super::{ImportWarning, Inline, append, warning};

fn han(c: char) -> bool {
    matches!(
        c as u32,
        0x3006..=0x3007
            | 0x3400..=0x4dbf
            | 0x4e00..=0x9fff
            | 0xf900..=0xfaff
            | 0x20000..=0x2ffff
            | 0x30000..=0x323af
    )
}

fn implicit_base(text: &str) -> usize {
    let mut start = text.len();
    let mut has_han = false;
    for (index, grapheme) in text.grapheme_indices(true).rev() {
        let c = grapheme.chars().next().unwrap();
        if han(c) {
            has_han = true;
            start = index;
        } else if matches!(c, '々' | '〻' | 'ヶ' | 'ヵ') {
            start = index;
        } else {
            break;
        }
    }
    if !has_han {
        return text.len();
    }
    // Iteration signs may extend a run, but cannot be its first grapheme.
    while start < text.len() {
        let c = text[start..].chars().next().unwrap();
        if !matches!(c, '々' | '〻' | 'ヶ' | 'ヵ') {
            break;
        }
        start += c.len_utf8();
    }
    start
}

fn boundary(text: &str, index: usize) -> bool {
    // Ask at the requested offset; scanning every preceding grapheme for every ruby
    // turned a whole-novel TXT import into quadratic work.
    unicode_segmentation::GraphemeCursor::new(index, text.len(), true)
        .is_boundary(text, 0)
        .unwrap_or(false)
}

fn pair(text: &str, open: usize) -> Option<(usize, &str)> {
    if !text[open..].starts_with('《') || text[open..].starts_with("《《") {
        return None;
    }
    let begin = open + '《'.len_utf8();
    let end = begin + text[begin..].find('》')?;
    let reading = &text[begin..end];
    let after = end + '》'.len_utf8();
    if reading.trim().is_empty()
        || reading.contains(['\r', '\n', '《', '<', '>'])
        || !boundary(text, begin)
        || !boundary(text, after)
    {
        return None;
    }
    Some((after, reading))
}

/// Consume an entire candidate so malformed/nested markup cannot be partly reinterpreted.
pub(super) fn html_extent(text: &str) -> usize {
    let text = &text[..text.find('\n').unwrap_or(text.len())];
    if text.starts_with("<ruby") {
        return text
            .find("</ruby>")
            .map_or(text.len(), |end| end + "</ruby>".len());
    }
    if text.starts_with("<!--") {
        return text.find("-->").map_or(text.len(), |end| end + 3);
    }
    // A tiny tokenizer, not tag stripping: quoted '>' is part of an attribute.
    let mut quote = None;
    let mut tag_end = text.len();
    for (index, c) in text.char_indices() {
        match (quote, c) {
            (Some(q), c) if q == c => quote = None,
            (None, '\'' | '"') => quote = Some(c),
            (None, '>') => {
                tag_end = index + 1;
                break;
            }
            _ => {}
        }
    }
    let name_end = text[1..]
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .map_or(text.len(), |i| i + 1);
    let name = &text[1..name_end];
    if !name.is_empty() && !text[..tag_end].ends_with("/>") {
        let close = format!("</{name}>");
        if let Some(end) = text[tag_end..].find(&close) {
            return tag_end + end + close.len();
        }
    }
    tag_end
}

fn simple_html(text: &str) -> Option<(&str, &str)> {
    let body = text.strip_prefix("<ruby>")?.strip_suffix("</ruby>")?;
    let (before, after) = body.split_once("<rt>")?;
    let (reading, suffix) = after.split_once("</rt>")?;
    let (base, prefix_rp) = if let Some(rest) = before.strip_prefix("<rb>") {
        rest.split_once("</rb>")?
    } else if let Some((base, _)) = before.split_once("<rp>") {
        (base, &before[base.len()..])
    } else {
        (before, "")
    };
    fn rp(text: &str) -> bool {
        text.is_empty()
            || text
                .strip_prefix("<rp>")
                .and_then(|t| t.strip_suffix("</rp>"))
                .is_some_and(|t| !t.contains(['<', '>', '\n', '\r']))
    }
    if base.is_empty()
        || reading.is_empty()
        || base.contains(['<', '>', '\n', '\r', '&'])
        || reading.contains(['<', '>', '\n', '\r', '&'])
        || !rp(prefix_rp)
        || !rp(suffix)
    {
        return None;
    }
    Some((base, reading))
}

fn aozora_annotation_end(tail: &str) -> Option<usize> {
    let line_end = tail.find(['\r', '\n']).unwrap_or(tail.len());
    let mut depth = 0usize;
    for (index, c) in tail[..line_end].char_indices() {
        match c {
            '［' => depth += 1,
            '］' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index + '］'.len_utf8());
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn parse_inlines(
    text: &str,
    offset: usize,
    ruby: bool,
    emphasis: bool,
    warnings: &mut Vec<ImportWarning>,
) -> Vec<Inline> {
    parse_inlines_inner(text, offset, ruby, emphasis, warnings, None)
}

pub(super) fn parse_inlines_inner(
    text: &str,
    offset: usize,
    ruby: bool,
    emphasis: bool,
    warnings: &mut Vec<ImportWarning>,
    mut protected: Option<&mut Vec<Range<usize>>>,
) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut cursor = 0;
    let mut plain = 0;
    while cursor < text.len() {
        let tail = &text[cursor..];
        let mut parsed = None;
        if tail.starts_with('<')
            && tail
                .chars()
                .nth(1)
                .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'))
        {
            let end = cursor + html_extent(tail);
            append(&mut out, &text[plain..cursor], emphasis);
            let literal = &text[cursor..end];
            if let Some((base, reading)) = (ruby && boundary(text, end))
                .then(|| simple_html(literal))
                .flatten()
            {
                if let Some(ranges) = protected.as_deref_mut() {
                    ranges.push(offset + cursor..offset + end);
                }
                out.push(Inline::Ruby {
                    base: base.into(),
                    reading: reading.into(),
                    byte_start: offset + cursor,
                    byte_end: offset + end,
                });
            } else {
                if ruby
                    && (literal.contains('《') || literal.contains("<ruby"))
                    && let Some(ranges) = protected.as_deref_mut()
                {
                    ranges.push(offset + cursor..offset + end);
                }
                warning(
                    warnings,
                    offset + cursor..offset + end,
                    "未解释的 HTML 或复杂/破损 ruby；原样保留，仅作为不可信文本显示",
                );
                append(&mut out, literal, emphasis);
            }
            cursor = end;
            plain = cursor;
            continue;
        }
        if ruby && tail.starts_with("《《") {
            if let Some(close) = tail[6..].find("》》") {
                let end = cursor + 6 + close + 6;
                if boundary(text, cursor + 6)
                    && boundary(text, end)
                    && !tail[6..6 + close].contains(['\n', '\r', '《', '》'])
                {
                    parsed = Some((
                        cursor,
                        end,
                        Inline::Emphasis {
                            text: tail[6..6 + close].into(),
                        },
                    ));
                }
            }
            if parsed.is_none() {
                // Persisted parser v1 stores the remainder of the paragraph for these warnings;
                // changing the range or message breaks source validation on existing v1 manifests.
                warning(
                    warnings,
                    offset + cursor..offset + text.len(),
                    "破损的日文强调标记；保留字面文字",
                );
                // Do not reinterpret its second opening bracket as a ruby opener.
                cursor += tail.graphemes(true).take(2).map(str::len).sum::<usize>();
                continue;
            }
        } else if ruby && (tail.starts_with('｜') || tail.starts_with('|')) {
            let base_start = cursor + tail.chars().next().unwrap().len_utf8();
            if let Some(relative) = text[base_start..].find('《') {
                let open = base_start + relative;
                let base = &text[base_start..open];
                if !base.is_empty()
                    && !base.starts_with([' ', '\t', '　'])
                    && boundary(text, base_start)
                    && boundary(text, open)
                    && !base.contains([
                        '\n', '\r', '|', '｜', '《', '》', '<', '>', '。', '！', '？', '「', '」',
                        '『', '』',
                    ])
                    && let Some((end, reading)) = pair(text, open)
                {
                    parsed = Some((
                        cursor,
                        end,
                        Inline::Ruby {
                            base: base.into(),
                            reading: reading.into(),
                            byte_start: offset + cursor,
                            byte_end: offset + end,
                        },
                    ));
                }
            }
        } else if ruby && tail.starts_with('《') {
            let start = plain + implicit_base(&text[plain..cursor]);
            if start < cursor
                && let Some((end, reading)) = pair(text, cursor)
            {
                parsed = Some((
                    start,
                    end,
                    Inline::Ruby {
                        base: text[start..cursor].into(),
                        reading: reading.into(),
                        byte_start: offset + start,
                        byte_end: offset + end,
                    },
                ));
            }
            if parsed.is_none() {
                warning(
                    warnings,
                    offset + cursor..offset + text.len(),
                    "无法确定 ruby 基底或注音未闭合；保留字面文字",
                );
            }
        } else if ruby && tail.starts_with("［＃") {
            warning(
                warnings,
                offset + cursor..offset + text.len(),
                "暂不支持青空文库批注；保留字面文字",
            );
            if let Some(rel_end) = aozora_annotation_end(tail) {
                cursor += rel_end;
                continue;
            }
        }
        if let Some((start, end, inline)) = parsed {
            if let Some(ranges) = protected.as_deref_mut() {
                ranges.push(offset + start..offset + end);
            }
            append(&mut out, &text[plain..start], emphasis);
            out.push(inline);
            cursor = end;
            plain = end;
        } else {
            // Advancing by grapheme, not scalar, prevents splitting combining sequences.
            cursor += tail.graphemes(true).next().unwrap().len();
        }
    }
    append(&mut out, &text[plain..], emphasis);
    out
}
