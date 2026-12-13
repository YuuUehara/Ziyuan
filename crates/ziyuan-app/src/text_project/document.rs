//! Conservative TXT/CommonMark import. Offsets always address the untouched UTF-8 input.
//!
//! This is not a full Aozora or HTML dialect parser. Implicit ruby accepts a contiguous
//! run of Han graphemes (including supplementary Han); 々/〻 extend an existing run,
//! never start one. Combining marks stay with their grapheme, and kana ends the run.
//! HTML is data, not a rendering instruction: only the documented single-pair ruby
//! subset is interpreted, and all other HTML is retained literally with a warning.
//! The HTML subset uses exact lowercase, attribute-free tags on one line, one rt,
//! an optional rb around the base, and optional rp before/after rt. Entities inside
//! HTML ruby are deliberately not decoded. Markdown escapes/entities are decoded by
//! CommonMark but are not used to construct ruby with guessed byte coordinates.
use std::ops::Range;

use pulldown_cmark::{Event, HeadingLevel, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;

use super::{Result, invalid};

mod inlines;
use inlines::{html_extent, parse_inlines, parse_inlines_inner};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceFormat {
    Text,
    Markdown,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ParseOptions {
    pub ruby: bool,
    pub heading_level: Option<u8>,
    #[serde(skip_serializing_if = "TextParagraphs::is_default")]
    pub text_paragraphs: TextParagraphs,
    #[serde(skip_serializing_if = "is_false")]
    pub split_long_paragraphs: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextParagraphs {
    #[default]
    BlankLines,
    Lines,
}
impl TextParagraphs {
    fn is_default(&self) -> bool {
        *self == Self::BlankLines
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Inline {
    Text {
        text: String,
    },
    Ruby {
        base: String,
        reading: String,
        byte_start: usize,
        byte_end: usize,
    },
    Emphasis {
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentParagraph {
    pub byte_start: usize,
    pub byte_end: usize,
    pub text: String,
    pub inlines: Vec<Inline>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportWarning {
    pub byte_start: usize,
    pub byte_end: usize,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedChapter {
    pub title: String,
    pub byte_start: usize,
    pub byte_end: usize,
    pub paragraphs: Vec<DocumentParagraph>,
    pub warnings: Vec<ImportWarning>,
}

/// Derive translation material without modifying, normalizing, or re-encoding the source.
pub fn parse_document(
    bytes: &[u8],
    format: SourceFormat,
    options: &ParseOptions,
    fallback_title: &str,
) -> Result<Vec<ParsedChapter>> {
    if !matches!(options.heading_level, None | Some(1 | 2)) {
        return Err(invalid("分章标题级别仅支持 1 或 2；或不设置以整文件导入"));
    }
    let source = std::str::from_utf8(bytes)
        .map_err(|_| invalid(format!("{fallback_title}: 仅接受 UTF-8 TXT/Markdown")))?;
    let bom = usize::from(source.starts_with('\u{feff}')) * 3;
    let mut boundaries = Vec::new();
    if format == SourceFormat::Markdown
        && let Some(level) = options.heading_level
    {
        let mut nested = 0usize;
        let mut heading: Option<(usize, String)> = None;
        for (event, range) in Parser::new(&source[bom..]).into_offset_iter() {
            match event {
                Event::Start(Tag::BlockQuote(_) | Tag::List(_) | Tag::Item) => nested += 1,
                Event::End(TagEnd::BlockQuote(_) | TagEnd::List(_) | TagEnd::Item) => nested -= 1,
                Event::Start(Tag::Heading { level: h, .. })
                    if nested == 0 && heading_number(h) == level =>
                {
                    heading = Some((range.start + bom, String::new()));
                }
                Event::Text(t) | Event::Code(t) if heading.is_some() => {
                    heading.as_mut().unwrap().1.push_str(&t);
                }
                Event::SoftBreak | Event::HardBreak if heading.is_some() => {
                    heading.as_mut().unwrap().1.push(' ');
                }
                Event::End(TagEnd::Heading(_)) => {
                    if let Some((start, title)) = heading.take() {
                        boundaries.push((start, range.end + bom, title));
                    }
                }
                _ => {}
            }
        }
    }
    let mut sections = Vec::new();
    if boundaries.is_empty() {
        sections.push((0, bom, source.len(), fallback_title.to_owned()));
    } else {
        let first = boundaries[0].0;
        if !source[bom..first].trim().is_empty() {
            sections.push((0, bom, first, fallback_title.to_owned()));
        }
        for (index, (start, body, title)) in boundaries.iter().enumerate() {
            let end = boundaries.get(index + 1).map_or(source.len(), |b| b.0);
            sections.push((
                if index == 0 && sections.is_empty() {
                    0
                } else {
                    *start
                },
                *body,
                end,
                title.clone(),
            ));
        }
    }
    let mut chapters = Vec::new();
    for (start, body, end, title) in sections {
        let mut chapter = ParsedChapter {
            title,
            byte_start: start,
            byte_end: end,
            paragraphs: Vec::new(),
            warnings: Vec::new(),
        };
        match format {
            SourceFormat::Text => text_paragraphs(source, body..end, options, &mut chapter),
            SourceFormat::Markdown => markdown_paragraphs(source, body..end, options, &mut chapter),
        }
        if format == SourceFormat::Text && options.split_long_paragraphs {
            split_long_text(source, options, &mut chapter)?;
        }
        if !chapter.paragraphs.iter().any(|p| !p.text.trim().is_empty()) {
            return Err(invalid(format!(
                "{}: 原文为空或没有可翻译正文（字节 {start}..{end}）；请补充正文、调整分章级别或改用普通文本导入",
                chapter.title
            )));
        }
        chapters.push(chapter);
    }
    Ok(chapters)
}

fn heading_number(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn warning(out: &mut Vec<ImportWarning>, range: Range<usize>, message: &str) {
    out.push(ImportWarning {
        byte_start: range.start,
        byte_end: range.end,
        message: message.into(),
    });
}

fn visible(inline: &Inline) -> &str {
    match inline {
        Inline::Text { text } | Inline::Emphasis { text } => text,
        Inline::Ruby { base, .. } => base,
    }
}

fn append(out: &mut Vec<Inline>, text: &str, emphasis: bool) {
    if text.is_empty() {
        return;
    }
    let text = text.replace("\r\n", "\n");
    match (out.last_mut(), emphasis) {
        (Some(Inline::Text { text: last }), false)
        | (Some(Inline::Emphasis { text: last }), true) => last.push_str(&text),
        (_, true) => out.push(Inline::Emphasis { text }),
        (_, false) => out.push(Inline::Text { text }),
    }
}

fn finish(out: &mut ParsedChapter, range: Range<usize>, inlines: Vec<Inline>) {
    let text: String = inlines.iter().map(visible).collect();
    if !text.trim().is_empty() {
        out.paragraphs.push(DocumentParagraph {
            byte_start: range.start,
            byte_end: range.end,
            text,
            inlines,
        });
    }
}

fn text_paragraphs(
    source: &str,
    range: Range<usize>,
    options: &ParseOptions,
    out: &mut ParsedChapter,
) {
    let mut start = None;
    let mut end = range.start;
    let mut offset = range.start;
    for line in source[range.clone()].split_inclusive('\n') {
        let body = match line.strip_suffix('\n') {
            Some(body) => body.strip_suffix('\r').unwrap_or(body),
            None => line,
        };
        if body.trim().is_empty() {
            if let Some(begin) = start.take() {
                let inlines = parse_inlines(
                    &source[begin..end],
                    begin,
                    options.ruby,
                    false,
                    &mut out.warnings,
                );
                finish(out, begin..end, inlines);
            }
        } else {
            start.get_or_insert(offset);
            end = offset + body.len();
            if options.text_paragraphs == TextParagraphs::Lines {
                let begin = start.take().expect("nonempty line has a start");
                let inlines = parse_inlines(
                    &source[begin..end],
                    begin,
                    options.ruby,
                    false,
                    &mut out.warnings,
                );
                finish(out, begin..end, inlines);
            }
        }
        offset += line.len();
    }
    if let Some(begin) = start {
        let inlines = parse_inlines(
            &source[begin..end],
            begin,
            options.ruby,
            false,
            &mut out.warnings,
        );
        finish(out, begin..end, inlines);
    }
}

/// Only an explicitly opted-in TXT import gains working paragraphs. Source ranges remain
/// contiguous inside each original paragraph, and annotated spans are indivisible.
fn split_long_text(
    source: &str,
    options: &ParseOptions,
    chapter: &mut ParsedChapter,
) -> Result<()> {
    const BUDGET: usize = super::DEFAULT_BLOCK_BYTES - 1024;
    fn encoded_size(p: &DocumentParagraph) -> Result<usize> {
        let annotated = p.inlines.iter().any(|i| !matches!(i, Inline::Text { .. }));
        Ok(super::PromptBlock {
            schema_version: 1,
            block_id: "c00000000-b00000000".into(),
            paragraphs: vec![super::BlockParagraph {
                id: "c00000000-p00000000".into(),
                text: p.text.clone(),
                inlines: if annotated {
                    p.inlines.clone()
                } else {
                    Vec::new()
                },
            }],
        }
        .serialized()?
        .len())
    }
    fn paragraph(source: &str, start: usize, end: usize, ruby: bool) -> DocumentParagraph {
        let inlines = parse_inlines(&source[start..end], start, ruby, false, &mut Vec::new());
        DocumentParagraph {
            byte_start: start,
            byte_end: end,
            text: inlines.iter().map(visible).collect(),
            inlines,
        }
    }
    fn ends_sentence(prefix: &str) -> bool {
        let trimmed = prefix.trim_end_matches(['」', '』', '”', '’', '）', ')']);
        trimmed.ends_with(['。', '！', '？', '.', '!', '?', '\n'])
            && (trimmed.len() == prefix.len() || !trimmed.ends_with('\n'))
    }
    let mut out = Vec::new();
    for original in std::mem::take(&mut chapter.paragraphs) {
        let annotated = original
            .inlines
            .iter()
            .any(|i| !matches!(i, Inline::Text { .. }));
        if !annotated && original.text.len() * 6 + 256 <= BUDGET {
            out.push(original);
            continue;
        }
        if encoded_size(&original)? <= BUDGET {
            out.push(original);
            continue;
        }
        let start = original.byte_start;
        let end = original.byte_end;
        let mut protected = Vec::new();
        // Collect exact protected spans using the inline parser itself so malformed markup
        // never blocks splitting and unparsed HTML is never reinterpreted across a cut.
        if options.ruby {
            parse_inlines_inner(
                &source[start..end],
                start,
                true,
                false,
                &mut Vec::new(),
                Some(&mut protected),
            );
        }
        protected.sort_by_key(|r| r.start);
        let mut protected_index = 0;
        let boundaries: Vec<usize> = source[start..end]
            .grapheme_indices(true)
            .map(|(i, g)| start + i + g.len())
            .filter(|n| {
                while protected.get(protected_index).is_some_and(|r| r.end <= *n) {
                    protected_index += 1;
                }
                !protected
                    .get(protected_index)
                    .is_some_and(|r| r.start < *n && *n < r.end)
            })
            .collect();
        let mut begin = start;
        let before = out.len();
        while begin < end {
            let from = boundaries.partition_point(|n| *n <= begin);
            let until = boundaries
                .partition_point(|n| *n <= begin.saturating_add(super::DEFAULT_BLOCK_BYTES));
            let available = &boundaries[from..until];
            let mut low = 0;
            let mut high = available.len();
            // Encoding length is monotonic at safe inline boundaries.
            while low < high {
                let middle = (low + high) / 2;
                if encoded_size(&paragraph(source, begin, available[middle], options.ruby))?
                    <= BUDGET
                {
                    low = middle + 1;
                } else {
                    high = middle;
                }
            }
            if low == 0 {
                return Err(invalid(format!(
                    "{}：一处注音、强调标记或连续字形过长，无法完整放入译稿工作段；请缩短该处标记，或关闭注音解析后重新预览（原文字节 {begin}..{end}）",
                    chapter.title
                )));
            }
            let maximum = available[low - 1];
            // Prefer a sentence end in the latter half; otherwise retain a whole grapheme.
            let cut = if maximum == end {
                end
            } else {
                available[..low]
                    .iter()
                    .rev()
                    .copied()
                    .find(|n| *n >= begin + (maximum - begin) / 2 && ends_sentence(&source[..*n]))
                    .unwrap_or(maximum)
            };
            out.push(paragraph(source, begin, cut, options.ruby));
            begin = cut;
        }
        if out[before..]
            .iter()
            .map(|p| p.text.as_str())
            .collect::<String>()
            != original.text
        {
            return Err(invalid(format!(
                "{}：长段中的复杂标记无法完整拆分；请调整该处标记后重新预览（原文字节 {start}..{end}）",
                chapter.title
            )));
        }
        warning(
            &mut chapter.warnings,
            start..end,
            &format!(
                "长段已按句末或完整字形分为 {} 个译稿工作段；原文副本保持不变。",
                out.len() - before
            ),
        );
    }
    chapter.paragraphs = out;
    Ok(())
}

fn markdown_paragraphs(
    source: &str,
    section: Range<usize>,
    options: &ParseOptions,
    out: &mut ParsedChapter,
) {
    let mut current: Option<(Range<usize>, Vec<Inline>)> = None;
    let mut emphasis = 0usize;
    let mut code = false;
    let mut consumed = 0usize;
    for (event, local) in Parser::new(&source[section.clone()]).into_offset_iter() {
        let range = local.start + section.start..local.end + section.start;
        match event {
            Event::Start(Tag::CodeBlock(_)) => {
                code = true;
            }
            Event::End(TagEnd::CodeBlock) => {
                code = false;
            }
            _ if code => {}
            Event::Start(Tag::Paragraph | Tag::Heading { .. }) => {
                if let Some((r, items)) = current.take() {
                    finish(out, r, items);
                }
                current = Some((range, Vec::new()));
            }
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_)) => {
                if let Some((mut r, items)) = current.take() {
                    r.end = range.end;
                    finish(out, r, items);
                }
            }
            Event::End(TagEnd::Item) => {
                if let Some((r, items)) = current.take() {
                    finish(out, r, items);
                }
            }
            Event::Start(Tag::Emphasis | Tag::Strong) => emphasis += 1,
            Event::End(TagEnd::Emphasis | TagEnd::Strong) => emphasis -= 1,
            Event::Start(Tag::Image { .. }) => warning(
                &mut out.warnings,
                range,
                "图片不交给模型；仅保留替代文字，不读取图片地址",
            ),
            Event::Text(text) if range.start >= consumed => {
                let (r, items) = current.get_or_insert_with(|| (range.clone(), Vec::new()));
                r.end = r.end.max(range.end);
                // Escapes/entities can change byte lengths. Do not invent a source mapping.
                if source[range.clone()] == *text {
                    items.extend(parse_inlines(
                        &text,
                        range.start,
                        options.ruby,
                        emphasis > 0,
                        &mut out.warnings,
                    ));
                } else {
                    append(items, &text, emphasis > 0);
                }
            }
            Event::Html(_)
                if range.start >= consumed && !source[range.clone()].starts_with("<ruby") =>
            {
                warning(
                    &mut out.warnings,
                    range.clone(),
                    "未解释的 HTML 块；原样保留，仅作为不可信文本显示",
                );
                let (r, items) = current.get_or_insert_with(|| (range.clone(), Vec::new()));
                r.end = r.end.max(range.end);
                append(items, &source[range], emphasis > 0);
            }
            Event::Html(_) | Event::InlineHtml(_) if range.start >= consumed => {
                let mut end = range.end;
                end = end.max(html_extent(&source[range.start..section.end]) + range.start);
                consumed = end;
                let (r, items) = current.get_or_insert_with(|| (range.start..end, Vec::new()));
                r.end = r.end.max(end);
                items.extend(parse_inlines(
                    &source[range.start..end],
                    range.start,
                    options.ruby,
                    emphasis > 0,
                    &mut out.warnings,
                ));
            }
            Event::SoftBreak | Event::HardBreak if range.start >= consumed => {
                if let Some((r, items)) = current.as_mut() {
                    r.end = r.end.max(range.end);
                    append(items, "\n", emphasis > 0);
                }
            }
            Event::Rule => warning(
                &mut out.warnings,
                range,
                "分隔线保留在原件中，不作为翻译正文",
            ),
            Event::Start(Tag::HtmlBlock) => {
                if let Some((r, items)) = current.take() {
                    finish(out, r, items);
                }
                current = Some((range, Vec::new()));
            }
            Event::End(TagEnd::HtmlBlock) => {
                if let Some((r, items)) = current.take() {
                    finish(out, r, items);
                }
            }
            Event::Code(_) => {} // Inline code, like fenced/indented code, stays only in raw.
            Event::FootnoteReference(_)
            | Event::TaskListMarker(_)
            | Event::InlineMath(_)
            | Event::DisplayMath(_) => {
                warning(
                    &mut out.warnings,
                    range.clone(),
                    "暂不支持此 Markdown 节点；按字面保留",
                );
                let (_, items) = current.get_or_insert_with(|| (range.clone(), Vec::new()));
                append(items, &source[range], false);
            }
            _ => {}
        }
    }
    if let Some((r, items)) = current {
        finish(out, r, items);
    }
}

#[cfg(test)]
mod tests;
