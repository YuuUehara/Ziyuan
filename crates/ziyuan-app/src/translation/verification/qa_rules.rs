//! 确定性译稿 QA 规则检测器（纯函数、零 I/O、零模型调用）。

use std::collections::{BTreeMap, BTreeSet, HashSet};

pub(super) fn format_number_mismatch(source_digits: &str, target_digits: &str) -> String {
    fn show(d: &str) -> &str {
        if d.is_empty() { "无" } else { d }
    }
    format!(
        "数字不一致：原文含 {}，译文含 {}。",
        show(source_digits),
        show(target_digits)
    )
}

pub(super) fn collect_allowed_glossary_terms(
    context: Option<&super::super::ContextSnapshot>,
) -> Vec<String> {
    let mut allowed = Vec::new();
    if let Some(context) = context {
        match &context.glossary {
            crate::translation::Glossary::Legacy(entries) => {
                for entry in entries {
                    allowed.extend(
                        entry
                            .allowed
                            .iter()
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                    );
                }
            }
            crate::translation::Glossary::Structured(glossary) => {
                for term in &glossary.terms {
                    allowed.extend(
                        term.allowed
                            .iter()
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                    );
                }
                for person in &glossary.persons {
                    let name = person.name.trim();
                    if !name.is_empty() {
                        allowed.push(name.to_owned());
                    }
                    allowed.extend(
                        person
                            .aliases
                            .iter()
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned),
                    );
                }
            }
        }
    }
    allowed.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    allowed.dedup();
    allowed
}

/// 收集上下文与本地资料草稿中已登记的原文术语／人名／别名，避免对已收录词条重复发出未收录专名提示。
pub(super) fn collect_registered_source_terms(
    context: Option<&super::super::ContextSnapshot>,
    draft: Option<&super::super::MaterialDraft>,
) -> BTreeSet<String> {
    let mut registered = BTreeSet::new();
    let mut push = |raw: &str| {
        let s = raw.trim();
        if !s.is_empty() {
            registered.insert(s.to_owned());
            registered.insert(s.to_lowercase());
        }
    };
    if let Some(context) = context {
        match &context.glossary {
            crate::translation::Glossary::Legacy(entries) => {
                for entry in entries {
                    push(&entry.source);
                }
            }
            crate::translation::Glossary::Structured(glossary) => {
                for term in &glossary.terms {
                    push(&term.source);
                }
                for person in &glossary.persons {
                    push(&person.name);
                    for alias in &person.aliases {
                        push(alias);
                    }
                }
            }
        }
    }
    if let Some(draft) = draft {
        for term in &draft.material.terms {
            push(&term.source);
        }
        for person in &draft.material.persons {
            push(&person.name);
            for alias in &person.aliases {
                push(alias);
            }
        }
    }
    registered
}

fn mask_allowed_terms(text: &str, allowed: &[String]) -> String {
    let mut masked = text.to_owned();
    for term in allowed {
        if masked.contains(term.as_str()) {
            masked = masked.replace(term.as_str(), " ");
        }
    }
    masked
}

fn is_japanese_kana(ch: char) -> bool {
    matches!(ch, '\u{3040}'..='\u{309F}')
        || (matches!(ch, '\u{30A1}'..='\u{30FF}') && !matches!(ch, '・' | 'ー'))
}

fn is_katakana_letter(ch: char) -> bool {
    matches!(ch, '\u{30A1}'..='\u{30FA}')
}

fn is_hangul(ch: char) -> bool {
    matches!(
        ch,
        '\u{AC00}'..='\u{D7A3}' | '\u{1100}'..='\u{11FF}' | '\u{3131}'..='\u{318E}'
    )
}

fn is_cyrillic(ch: char) -> bool {
    matches!(ch, '\u{0400}'..='\u{04FF}')
}

fn first_script_run(
    text: &str,
    predicate: impl Fn(char) -> bool,
    extend: impl Fn(char) -> bool,
) -> Option<String> {
    let mut run = String::new();
    for ch in text.chars() {
        if run.is_empty() {
            if predicate(ch) {
                run.push(ch);
            }
        } else if predicate(ch) || extend(ch) {
            if run.chars().count() < 16 {
                run.push(ch);
            }
        } else {
            break;
        }
    }
    (!run.is_empty()).then_some(run)
}

fn extract_western_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_alphabetic() || ((ch == '-' || ch == '\'') && !current.is_empty()) {
            current.push(ch);
        } else if !current.is_empty() {
            let trimmed = current.trim_matches(['-', '\'']);
            if !trimmed.is_empty() {
                words.push(trimmed.to_owned());
            }
            current.clear();
        }
    }
    let trimmed = current.trim_matches(['-', '\'']);
    if !trimmed.is_empty() {
        words.push(trimmed.to_owned());
    }
    words
}

pub(super) fn detect_source_script_leak(
    source_language: &str,
    source: &str,
    target: &str,
    allowed: &[String],
) -> Option<String> {
    let masked = mask_allowed_terms(target, allowed);
    match source_language {
        "ja" => first_script_run(&masked, is_japanese_kana, |ch| ch == 'ー')
            .map(|sample| format!("译文残留日语假名「{sample}」，请确认是否漏译。")),
        "ko" => first_script_run(&masked, is_hangul, |_| false)
            .map(|sample| format!("译文残留韩文字符「{sample}」，请确认是否漏译。")),
        "ru" => first_script_run(&masked, is_cyrillic, |_| false)
            .map(|sample| format!("译文残留俄语西里尔字符「{sample}」，请确认是否漏译。")),
        "fr" | "de" | "es" | "it" => {
            const FR_DIACRITICS: &str = "éèêëàâçîïôùûüÿœæÉÈÊËÀÂÇÎÏÔÙÛÜŸŒÆ";
            const DE_DIACRITICS: &str = "äöüßÄÖÜ";
            const ES_DIACRITICS: &str = "áéíóúüñÁÉÍÓÚÜÑ";
            const IT_DIACRITICS: &str = "àèéìíîòóùúÀÈÉÌÍÎÒÓÙÚ";
            let diacritics = match source_language {
                "fr" => FR_DIACRITICS,
                "de" => DE_DIACRITICS,
                "es" => ES_DIACRITICS,
                _ => IT_DIACRITICS,
            };
            let source_words: HashSet<String> = extract_western_words(source)
                .into_iter()
                .map(|w| w.to_lowercase())
                .collect();
            for word in extract_western_words(&masked) {
                if word.chars().count() >= 2
                    && word.chars().any(|c| diacritics.contains(c))
                    && source_words.contains(&word.to_lowercase())
                {
                    return Some(format!("译文残留源语词「{word}」，请确认是否漏译。"));
                }
            }
            None
        }
        _ => None,
    }
}

fn strip_urls_with(text: &str, replacement: char) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("http://").or_else(|| rest.find("https://")) {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let end = tail
            .find(|c: char| {
                c.is_whitespace() || matches!(c, '）' | '」' | '』' | '》' | '】' | ')' | ']')
            })
            .unwrap_or(tail.len());
        out.push(replacement);
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

fn strip_urls(text: &str) -> String {
    strip_urls_with(text, ' ')
}

fn is_cjk_ideograph(ch: char) -> bool {
    matches!(ch, '\u{4E00}'..='\u{9FFF}' | '\u{3400}'..='\u{4DBF}')
}

pub(super) fn detect_punctuation_mismatch(target: &str) -> Option<String> {
    let cleaned = strip_urls(target);
    const PAIRS: &[(char, char, &str)] = &[
        ('「', '」', "「」"),
        ('『', '』', "『』"),
        ('“', '”', "“”"),
        ('《', '》', "《》"),
        ('（', '）', "（）"),
        ('【', '】', "【】"),
    ];
    let mut bad_pairs = Vec::new();
    for &(open, close, label) in PAIRS {
        let mut depth: i32 = 0;
        let mut broken = false;
        for ch in cleaned.chars() {
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth -= 1;
                if depth < 0 {
                    broken = true;
                    depth = 0;
                }
            }
        }
        if broken || depth != 0 {
            bad_pairs.push(label);
        }
    }
    let mut halfwidth = Vec::new();
    let mut prev: Option<char> = None;
    for ch in cleaned.chars() {
        if matches!(ch, ',' | '?' | '!' | ';' | ':')
            && prev.is_some_and(is_cjk_ideograph)
            && !halfwidth.contains(&ch)
        {
            halfwidth.push(ch);
        }
        prev = Some(ch);
    }
    let mut parts = Vec::new();
    if !bad_pairs.is_empty() {
        parts.push(format!("{}未配对", bad_pairs.join("、")));
    }
    if !halfwidth.is_empty() {
        let joined: Vec<String> = halfwidth.into_iter().map(|c| c.to_string()).collect();
        parts.push(format!("含贴近汉字的半角标点（{}）", joined.join("、")));
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("标点异常：{}。", parts.join("；")))
    }
}

/// 检出中文正文里混用的 ASCII 省略号（`...`）或双连字符破折号（`--`），建议规范为 `……`／`——`。
/// 仅在含至少 2 个汉字的段落生效，并先剥离 URL 以免误报链接或 CLI 参数。
pub(super) fn detect_ellipsis_dash_style(target: &str) -> Option<String> {
    let cleaned = strip_urls(target);
    let cjk_count = cleaned.chars().filter(|&c| is_cjk_ideograph(c)).count();
    if cjk_count < 2 {
        return None;
    }
    let has_ascii_ellipsis = cleaned.contains("...");
    let chars: Vec<char> = cleaned.chars().collect();
    let mut has_ascii_dash = false;
    let mut i = 0;
    while i + 1 < chars.len() {
        if chars[i] == '-' && chars[i + 1] == '-' {
            let mut end = i + 2;
            while end < chars.len() && chars[end] == '-' {
                end += 1;
            }
            let next_is_cli_flag = end < chars.len()
                && chars[end].is_ascii_alphabetic()
                && (i == 0 || chars[i - 1].is_whitespace());
            if !next_is_cli_flag {
                has_ascii_dash = true;
                break;
            }
            i = end;
            continue;
        }
        i += 1;
    }
    let mut parts = Vec::new();
    if has_ascii_ellipsis {
        parts.push("含 ASCII 省略号「...」（宜改为「……」）");
    }
    if has_ascii_dash {
        parts.push("含 ASCII 连字符破折号「--」（宜改为「——」）");
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("中文标点体例：{}。", parts.join("；")))
    }
}

/// 检出已配对但同级重复嵌套的中文引号（如 `“……“……”……”` 或 `「……「……」……」`），
/// 提示内层改用单引号 `‘’` 或双直角引号 `『』`；未配对情况由 `punctuation_mismatch` 负责，不重复报错。
pub(super) fn detect_quote_nesting(target: &str) -> Option<String> {
    let cleaned = strip_urls(target);
    const QUOTES: &[(char, char, &str, &str)] =
        &[('“', '”', "“”", "‘’"), ('「', '」', "「」", "『』")];
    let mut nested = Vec::new();
    for &(open, close, label, inner_hint) in QUOTES {
        let mut depth: i32 = 0;
        let mut max_depth: i32 = 0;
        let mut broken = false;
        for ch in cleaned.chars() {
            if ch == open {
                depth += 1;
                if depth > max_depth {
                    max_depth = depth;
                }
            } else if ch == close {
                depth -= 1;
                if depth < 0 {
                    broken = true;
                    break;
                }
            }
        }
        if !broken && depth == 0 && max_depth >= 2 {
            nested.push(format!("同级嵌套 {label}（内层宜用 {inner_hint}）"));
        }
    }
    if nested.is_empty() {
        None
    } else {
        Some(format!("引号层级异常：{}。", nested.join("；")))
    }
}

/// 检出中文正文内的异常全半角混排空格（段首全角缩进不报错）：
/// 1. 句内残留全角空格（`U+3000`）；
/// 2. 句内连续两个以上半角空格；
/// 3. 中文全角标点紧贴多余半角空格（如 `你好 ，世界`、`「 你好」`）。
pub(super) fn detect_cjk_spacing_anomaly(target: &str) -> Option<String> {
    let cleaned = strip_urls_with(target, 'X');
    let trimmed = cleaned.trim();
    let cjk_count = trimmed.chars().filter(|&c| is_cjk_ideograph(c)).count();
    if cjk_count < 2 {
        return None;
    }
    let has_inline_fullwidth_space = trimmed.contains('\u{3000}');
    let has_double_ascii_space = trimmed.contains("  ");
    let chars: Vec<char> = trimmed.chars().collect();
    let mut has_punct_space = false;
    for i in 0..chars.len() {
        if chars[i] != ' ' {
            continue;
        }
        let next_is_closing_or_pause = chars.get(i + 1).is_some_and(|&c| {
            matches!(
                c,
                '，' | '。' | '！' | '？' | '；' | '：' | '、' | '》' | '」' | '』' | '】' | '）'
            )
        });
        let prev_is_opening = i > 0 && matches!(chars[i - 1], '《' | '「' | '『' | '【' | '（');
        if next_is_closing_or_pause || prev_is_opening {
            has_punct_space = true;
            break;
        }
    }
    let mut parts = Vec::new();
    if has_inline_fullwidth_space {
        parts.push("句内含全角空格（U+3000）");
    }
    if has_double_ascii_space {
        parts.push("句内含连续半角空格");
    }
    if has_punct_space {
        parts.push("中文标点旁含多余半角空格");
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("中排空格异常：{}。", parts.join("；")))
    }
}

/// 跨块未收录高频专名变体只读提示所需段落样本。
pub(super) struct TranslatedParagraphSample<'a> {
    pub block_index: usize,
    pub block_id: &'a str,
    pub chapter_id: &'a str,
    pub chapter_title: &'a str,
    pub paragraph_id: &'a str,
    pub source_text: &'a str,
    pub target_text: &'a str,
}

/// 跨块未收录专名译法变体命中的单条只读提示。
pub(super) struct ProperNounVariantHit {
    pub block_index: usize,
    pub block: String,
    pub chapter_id: String,
    pub chapter_title: String,
    pub paragraph: String,
    pub message: String,
    pub source_text: String,
    pub target_text: String,
}

fn extract_unregistered_proper_candidates(
    source_language: &str,
    source: &str,
    registered: &BTreeSet<String>,
) -> Vec<String> {
    let mut out = BTreeSet::new();
    match source_language {
        "ja" => {
            let mut run = String::new();
            let mut kana_len = 0usize;
            let flush = |run: &mut String, kana_len: &mut usize, out: &mut BTreeSet<String>| {
                let trimmed = run.trim_matches('・');
                if *kana_len >= 3 && trimmed.chars().count() <= 24 && !registered.contains(trimmed)
                {
                    out.insert(trimmed.to_owned());
                }
                run.clear();
                *kana_len = 0;
            };
            for ch in source.chars() {
                if is_katakana_letter(ch) {
                    run.push(ch);
                    kana_len += 1;
                } else if !run.is_empty() && matches!(ch, 'ー' | '・') {
                    run.push(ch);
                } else if !run.is_empty() {
                    flush(&mut run, &mut kana_len, &mut out);
                }
            }
            if !run.is_empty() {
                flush(&mut run, &mut kana_len, &mut out);
            }
        }
        "en" | "fr" | "de" | "es" | "it" => {
            let chars: Vec<char> = source.chars().collect();
            let mut i = 0usize;
            let mut at_sentence_start = true;
            while i < chars.len() {
                let ch = chars[i];
                if ch.is_alphabetic() {
                    let start = i;
                    while i < chars.len()
                        && (chars[i].is_alphabetic() || matches!(chars[i], '-' | '\''))
                    {
                        i += 1;
                    }
                    let word: String = chars[start..i].iter().collect();
                    let trimmed = word.trim_matches(['-', '\'']);
                    if !at_sentence_start {
                        let mut it = trimmed.chars();
                        if let Some(first) = it.next() {
                            let rest_has_lower = it.any(|c| c.is_lowercase());
                            if first.is_uppercase()
                                && rest_has_lower
                                && trimmed.chars().count() >= 4
                                && trimmed.chars().count() <= 24
                                && !registered.contains(trimmed)
                                && !registered.contains(&trimmed.to_lowercase())
                            {
                                out.insert(trimmed.to_owned());
                            }
                        }
                    }
                    at_sentence_start = false;
                } else {
                    if matches!(ch, '.' | '!' | '?' | '\n' | '。' | '！' | '？') {
                        at_sentence_start = true;
                    } else if !ch.is_whitespace() && !matches!(ch, '"' | '\'' | '“' | '「' | '『')
                    {
                        at_sentence_start = false;
                    }
                    i += 1;
                }
            }
        }
        _ => {}
    }
    out.into_iter().collect()
}

fn cjk_bigrams(text: &str) -> BTreeSet<(char, char)> {
    let mut grams = BTreeSet::new();
    let mut prev: Option<char> = None;
    for ch in text.chars() {
        if is_cjk_ideograph(ch) {
            if let Some(p) = prev {
                grams.insert((p, ch));
            }
            prev = Some(ch);
        } else {
            prev = None;
        }
    }
    grams
}

/// 跨块检查未收录高频专名是否出现译法分歧（零 LLM、严格只读提示，最多返回 100 条）。
/// 仅当同一未收录专名出现在至少 2 个不同已译块，且对应各段中文译文不存在任何共同汉字双字词时发出提示，
/// 避免对译法一致的常见专名产生误报。
pub(super) fn detect_unregistered_term_variants(
    source_language: &str,
    registered: &BTreeSet<String>,
    allowed_targets: &[String],
    samples: &[TranslatedParagraphSample<'_>],
) -> Vec<ProperNounVariantHit> {
    let mut by_token: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, sample) in samples.iter().enumerate() {
        if sample.target_text.trim().is_empty()
            || sample.target_text.trim() == sample.source_text.trim()
        {
            continue;
        }
        for tok in
            extract_unregistered_proper_candidates(source_language, sample.source_text, registered)
        {
            by_token.entry(tok).or_default().push(idx);
        }
    }

    let masked_grams: Vec<BTreeSet<(char, char)>> = samples
        .iter()
        .map(|s| cjk_bigrams(&mask_allowed_terms(s.target_text, allowed_targets)))
        .collect();

    let mut hits = Vec::new();
    for (token, occs) in by_token {
        let distinct_blocks: BTreeSet<usize> =
            occs.iter().map(|&i| samples[i].block_index).collect();
        if distinct_blocks.len() < 2 {
            continue;
        }
        let mut common: Option<BTreeSet<(char, char)>> = None;
        for &idx in &occs {
            let grams = &masked_grams[idx];
            common = Some(match common {
                None => grams.clone(),
                Some(prev) => prev.intersection(grams).copied().collect(),
            });
        }
        if common.is_none_or(|c| !c.is_empty()) {
            continue;
        }
        let first_block = samples[occs[0]].block_index;
        let first_set = &masked_grams[occs[0]];
        let target_idx = occs
            .iter()
            .copied()
            .find(|&idx| {
                samples[idx].block_index != first_block && masked_grams[idx].is_disjoint(first_set)
            })
            .or_else(|| {
                occs.iter()
                    .copied()
                    .find(|&idx| samples[idx].block_index != first_block)
            })
            .unwrap_or(occs[0]);
        let s = &samples[target_idx];
        hits.push(ProperNounVariantHit {
            block_index: s.block_index,
            block: s.block_id.to_owned(),
            chapter_id: s.chapter_id.to_owned(),
            chapter_title: s.chapter_title.to_owned(),
            paragraph: s.paragraph_id.to_owned(),
            message: format!(
                "未收录专名「{token}」跨 {} 块译法可能不一致（各处译文无共同汉字双字词；建议审阅并收入术语表，仅只读提示）。",
                distinct_blocks.len()
            ),
            source_text: s.source_text.to_owned(),
            target_text: s.target_text.to_owned(),
        });
        if hits.len() >= 100 {
            break;
        }
    }
    hits.sort_by(|a, b| {
        a.block_index
            .cmp(&b.block_index)
            .then_with(|| a.paragraph.cmp(&b.paragraph))
            .then_with(|| a.message.cmp(&b.message))
    });
    hits
}
