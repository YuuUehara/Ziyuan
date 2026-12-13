use super::*;

fn parse(
    text: &str,
    format: SourceFormat,
    ruby: bool,
    heading_level: Option<u8>,
) -> Vec<ParsedChapter> {
    parse_document(
        text.as_bytes(),
        format,
        &ParseOptions {
            ruby,
            heading_level,
            ..Default::default()
        },
        "原題",
    )
    .unwrap()
}

fn assert_ranges(source: &str, chapters: &[ParsedChapter]) {
    for chapter in chapters {
        assert!(chapter.byte_start <= chapter.byte_end);
        assert!(source.get(chapter.byte_start..chapter.byte_end).is_some());
        for p in &chapter.paragraphs {
            assert!(p.byte_start >= chapter.byte_start && p.byte_end <= chapter.byte_end);
            assert!(source.get(p.byte_start..p.byte_end).is_some());
            assert_eq!(p.text, p.inlines.iter().map(visible).collect::<String>());
            for item in &p.inlines {
                if let Inline::Ruby {
                    byte_start,
                    byte_end,
                    ..
                } = item
                {
                    assert!(*byte_start >= p.byte_start && *byte_end <= p.byte_end);
                    assert!(source.get(*byte_start..*byte_end).is_some());
                }
            }
        }
        for w in &chapter.warnings {
            assert!(w.byte_start >= chapter.byte_start && w.byte_end <= chapter.byte_end);
            assert!(!w.message.is_empty());
            assert!(source.get(w.byte_start..w.byte_end).is_some());
        }
    }
}

#[test]
fn document_default_text_preserves_old_punctuation_bom_and_crlf_ranges() {
    let source = "\u{feff}漢字（かんじ）(old)｜字《じ》《《強調》》\r\n次行\r\n \r\n終。\r\n";
    let chapters = parse(source, SourceFormat::Text, false, Some(1));
    assert_eq!(chapters.len(), 1); // TXT never guesses chapter headings.
    assert_eq!(chapters[0].byte_start, 0);
    assert_eq!(chapters[0].byte_end, source.len());
    let p = &chapters[0].paragraphs[0];
    assert_eq!(p.byte_start, 3);
    assert_eq!(
        &source[p.byte_start..p.byte_end],
        "漢字（かんじ）(old)｜字《じ》《《強調》》\r\n次行"
    );
    assert_eq!(p.text, "漢字（かんじ）(old)｜字《じ》《《強調》》\n次行");
    assert_eq!(chapters[0].paragraphs[1].text, "終。");
    assert_ranges(source, &chapters);
}

#[test]
fn document_mixed_ruby_and_emphasis_have_independent_exact_source_ranges() {
    let source = "前｜食べる《たべる》と|かな《カナ》漢字《かんじ》《《強調》》後";
    let chapters = parse(source, SourceFormat::Text, true, None);
    let p = &chapters[0].paragraphs[0];
    assert_eq!(p.text, "前食べるとかな漢字強調後");
    let ruby: Vec<_> = p
        .inlines
        .iter()
        .filter_map(|i| match i {
            Inline::Ruby {
                base,
                reading,
                byte_start,
                byte_end,
            } => Some((
                base.as_str(),
                reading.as_str(),
                &source[*byte_start..*byte_end],
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        ruby,
        [
            ("食べる", "たべる", "｜食べる《たべる》"),
            ("かな", "カナ", "|かな《カナ》"),
            ("漢字", "かんじ", "漢字《かんじ》")
        ]
    );
    assert!(p.inlines.contains(&Inline::Emphasis {
        text: "強調".into()
    }));
    assert!(chapters[0].warnings.is_empty());
    assert_ranges(source, &chapters);
}

#[test]
fn document_graphemes_kana_iteration_and_no_nfkc() {
    let source = "かな漢々《かんかん》、々字《じ》、かな《かな》、｜か\u{3099}ｶﾅ《ガカナ》、漢\u{301}《かん》、漢《かん》\u{301}";
    let chapters = parse(source, SourceFormat::Text, true, None);
    assert_eq!(
        chapters[0].paragraphs[0].text,
        "かな漢々、々字、かな《かな》、か\u{3099}ｶﾅ、漢\u{301}、漢《かん》\u{301}"
    );
    assert_ranges(source, &chapters);
    assert!(!chapters[0].warnings.is_empty());
}

#[test]
fn document_simple_html_optional_rb_rp_and_multiple_adjacent_groups() {
    for format in [SourceFormat::Text, SourceFormat::Markdown] {
        let source = "前<ruby><rb>漢字</rb><rp>（</rp><rt>かんじ</rt><rp>）</rp></ruby><ruby>名<rt>な</rt></ruby>後";
        let chapters = parse(source, format.clone(), true, None);
        assert_eq!(chapters[0].paragraphs[0].text, "前漢字名後");
        assert!(chapters[0].warnings.is_empty());
        assert_ranges(source, &chapters);
        let source = "<ruby>漢<rp>(</rp><rt>かん</rt><rp>)</rp></ruby>";
        let chapters = parse(source, format, true, None);
        assert_eq!(chapters[0].paragraphs[0].text, "漢");
    }
}

#[test]
fn document_unsupported_html_is_literal_and_warned_not_stripped() {
    let fixtures = [
        "<ruby class='x'>漢<rt>かん</rt></ruby>",
        "<ruby>漢<rt>かん</rt>字<rt>じ</rt></ruby>",
        "<ruby>漢<rt><ruby>字<rt>じ</rt></ruby></rt></ruby>",
        "<ruby>漢<rt>かん</rt>",
        "<script src='https://invalid.test/x'>alert(1)</script>",
        "<script>漢《かん》</script>",
        "<span title='a>b'>字《じ》</span>",
        "<!-- >漢《かん》 -->",
        "<img src='https://invalid.test/x' onerror='evil()'>",
    ];
    for format in [SourceFormat::Text, SourceFormat::Markdown] {
        for source in fixtures {
            let chapters = parse(source, format.clone(), true, None);
            assert_eq!(chapters[0].paragraphs[0].text, source);
            assert!(!chapters[0].warnings.is_empty(), "{source}");
            assert!(
                !chapters[0].paragraphs[0]
                    .inlines
                    .iter()
                    .any(|i| matches!(i, Inline::Ruby { .. }))
            );
            assert_ranges(source, &chapters);
        }
    }
}

#[test]
fn document_broken_ruby_and_unsupported_annotations_are_literal() {
    for source in ["字《じ", "｜字《", "《《強調》", "［＃傍点］字"] {
        let chapters = parse(source, SourceFormat::Text, true, None);
        assert_eq!(chapters[0].paragraphs[0].text, source);
        assert!(!chapters[0].warnings.is_empty());
        assert_ranges(source, &chapters);
    }
}

#[test]
fn document_markdown_preamble_and_only_top_level_headings_split() {
    let source = "\u{feff}前書き\r\n\r\n# 一\r\n本文\r\n\r\n```md\r\n# 偽\r\n```\r\n\r\n> # 引用\r\n> 引文\r\n\r\n- # 項目\r\n\r\n# 二\r\n後文\r\n";
    let chapters = parse(source, SourceFormat::Markdown, false, Some(1));
    assert_eq!(
        chapters
            .iter()
            .map(|c| c.title.as_str())
            .collect::<Vec<_>>(),
        ["原題", "一", "二"]
    );
    assert_eq!(chapters[0].paragraphs[0].text, "前書き");
    assert_eq!(chapters[0].byte_end, source.find("# 一").unwrap());
    assert_eq!(chapters[1].byte_start, chapters[0].byte_end);
    assert_eq!(
        chapters[1]
            .paragraphs
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>(),
        ["本文", "引用", "引文", "項目"]
    );
    assert_ranges(source, &chapters);
}

#[test]
fn document_markdown_rendering_omits_code_and_targets_but_warns_for_images() {
    let source = "# 題\n\n*強調*と**太字** [label](https://example.test/漢《かん》) `字《じ》`\n次行\n\n- 項目\n- ![代替](https://invalid.test/x)\n\n> 引用\n\n---\n\n```\nnot translated\n```\n";
    let chapters = parse(source, SourceFormat::Markdown, true, None);
    assert_eq!(
        chapters[0]
            .paragraphs
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>(),
        ["題", "強調と太字 label \n次行", "項目", "代替", "引用"]
    );
    let p = &chapters[0].paragraphs[1];
    assert!(p.inlines.contains(&Inline::Emphasis {
        text: "強調".into()
    }));
    assert!(p.inlines.contains(&Inline::Emphasis {
        text: "太字".into()
    }));
    assert_eq!(chapters[0].warnings.len(), 2);
    assert_ranges(source, &chapters);
}

#[test]
fn document_level_two_and_setext_titles_keep_raw_spelling() {
    let source = "第一\n----\n\n字《じ》\n\n## 第二\n\n文";
    let chapters = parse(source, SourceFormat::Markdown, true, Some(2));
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0].title, "第一");
    assert_eq!(chapters[1].title, "第二");
    assert_eq!(chapters[0].paragraphs[0].text, "字");
    assert_eq!(
        &source[chapters[0].byte_start..chapters[0].byte_end],
        "第一\n----\n\n字《じ》\n\n"
    );
    assert_ranges(source, &chapters);
}

#[test]
fn document_rejects_invalid_utf8_options_and_empty_chapters() {
    assert!(parse_document(&[0xff], SourceFormat::Text, &ParseOptions::default(), "題").is_err());
    assert!(
        parse_document(
            b"text",
            SourceFormat::Text,
            &ParseOptions {
                ruby: false,
                heading_level: Some(3),
                ..Default::default()
            },
            "題"
        )
        .is_err()
    );
    for (source, format, level) in [
        ("\u{feff}\r\n  ", SourceFormat::Text, None),
        ("# 空\n\n# 次\n文", SourceFormat::Markdown, Some(1)),
        ("# 空\n\n```\ncode\n```", SourceFormat::Markdown, Some(1)),
        (
            "```\ncode\n```\n\n# 次\n文",
            SourceFormat::Markdown,
            Some(1),
        ),
    ] {
        let error = parse_document(
            source.as_bytes(),
            format,
            &ParseOptions {
                ruby: true,
                heading_level: level,
                ..Default::default()
            },
            "題",
        )
        .unwrap_err();
        assert!(error.to_string().contains("正文"));
    }
}

#[test]
fn document_public_serialization_contract() {
    assert_eq!(
        serde_json::to_string(&SourceFormat::Markdown).unwrap(),
        "\"markdown\""
    );
    assert_eq!(
        serde_json::from_str::<ParseOptions>("{}").unwrap(),
        ParseOptions::default()
    );
    assert!(serde_json::from_str::<ParseOptions>("{\"unknown\":true}").is_err());
    let parsed = parse("字《じ》", SourceFormat::Text, true, None);
    let json = serde_json::to_string(&parsed).unwrap();
    assert!(json.contains("\"kind\":\"ruby\""));
    assert_eq!(
        serde_json::from_str::<Vec<ParsedChapter>>(&json).unwrap(),
        parsed
    );
}

#[test]
fn document_malformed_html_never_consumes_following_paragraphs() {
    let source = "前<ruby>漢<rt>かん\n\n次段</ruby>終\n\n<ruby>字<rt>じ</rt></ruby>\n<ruby>名<rt>な</rt></ruby>";
    let chapters = parse(source, SourceFormat::Markdown, true, None);
    assert_eq!(
        chapters[0]
            .paragraphs
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>(),
        ["前<ruby>漢<rt>かん", "次段</ruby>終", "字\n名"]
    );
    assert_ranges(source, &chapters);
}

#[test]
fn split_long_text_ignores_multiline_broken_emphasis_and_keeps_closing_quotes() {
    let broken = format!("《《未閉じた強調\n{}\n》》", "春の風。".repeat(8000));
    let chapters = parse_document(
        broken.as_bytes(),
        SourceFormat::Text,
        &ParseOptions {
            ruby: true,
            text_paragraphs: TextParagraphs::BlankLines,
            split_long_paragraphs: true,
            ..Default::default()
        },
        "長文",
    )
    .unwrap();
    assert!(chapters[0].paragraphs.len() > 1);
    assert_eq!(
        chapters[0]
            .paragraphs
            .iter()
            .map(|p| p.text.as_str())
            .collect::<String>(),
        broken
    );

    let quoted = format!(
        "{}「dialogue。」{}「next。」",
        "春。".repeat(7900),
        "夏。".repeat(4000)
    );
    let quote_chapters = parse_document(
        quoted.as_bytes(),
        SourceFormat::Text,
        &ParseOptions {
            ruby: true,
            text_paragraphs: TextParagraphs::Lines,
            split_long_paragraphs: true,
            ..Default::default()
        },
        "会話",
    )
    .unwrap();
    assert!(quote_chapters[0].paragraphs.len() > 1);
    assert!(!quote_chapters[0].paragraphs[1].text.starts_with("」"));

    let html_ruby = format!(
        "{}<script>漢《かん》</script>{}",
        "あ".repeat(15_990),
        "い".repeat(4000)
    );
    let html_chapters = parse_document(
        html_ruby.as_bytes(),
        SourceFormat::Text,
        &ParseOptions {
            ruby: true,
            text_paragraphs: TextParagraphs::Lines,
            split_long_paragraphs: true,
            ..Default::default()
        },
        "脚本",
    )
    .unwrap();
    assert_eq!(
        html_chapters[0]
            .paragraphs
            .iter()
            .map(|p| p.text.as_str())
            .collect::<String>(),
        html_ruby
    );
}

#[test]
fn document_aozora_counters_zero_nested_annotations_and_pipe_safety() {
    let source = "一ヶ月《いっかげつ》、市ヶ谷《いちがや》、一ヵ所《いっかしょ》、〆切《しめきり》、二〇〇〇《にせん》。";
    let chapters = parse(source, SourceFormat::Text, true, None);
    let p = &chapters[0].paragraphs[0];
    assert_eq!(p.text, "一ヶ月、市ヶ谷、一ヵ所、〆切、二〇〇〇。");
    assert!(chapters[0].warnings.is_empty());
    assert_ranges(source, &chapters);

    // Nested Aozora annotations and annotations containing 《》 are skipped cleanly without false ruby warnings.
    let annotated = "前［＃「※［＃「さんずい＋夬」］」に傍点］中［＃「漢字《かんじ》」は底本通り］後漢字《かんじ》";
    let chapters = parse(annotated, SourceFormat::Text, true, None);
    assert_eq!(chapters[0].warnings.len(), 2);
    assert!(
        chapters[0]
            .warnings
            .iter()
            .all(|w| w.message.contains("青空文库批注"))
    );
    assert_eq!(
        chapters[0].paragraphs[0].text,
        "前［＃「※［＃「さんずい＋夬」］」に傍点］中［＃「漢字《かんじ》」は底本通り］後漢字"
    );
    assert_ranges(annotated, &chapters);

    // Literal pipes or cross-sentence pipes must not swallow a later implicit ruby.
    let piped = "項目A | 項目B。漢字《かんじ》\n前｜後。別字《べつじ》";
    let chapters = parse(piped, SourceFormat::Text, true, None);
    let rubies: Vec<_> = chapters[0].paragraphs[0]
        .inlines
        .iter()
        .filter_map(|i| match i {
            Inline::Ruby { base, reading, .. } => Some((base.as_str(), reading.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(rubies, [("漢字", "かんじ"), ("別字", "べつじ")]);
    assert!(chapters[0].warnings.is_empty());
    assert_ranges(piped, &chapters);
}

#[test]
fn document_adversarial_fragments_keep_ranges_in_bounds_and_complete_inlines() {
    let fragments = [
        "字",
        "漢《かん》",
        "｜かな《かな》",
        "《《強調》》",
        "《《",
        "》》",
        "<ruby>",
        "</ruby>",
        "<rt>かん</rt>",
        "\u{301}",
        "\u{600}",
        "`code`",
        "\r\n",
        "\n\n",
        "- ",
        "**",
        "![alt](x)",
    ];
    for first in fragments {
        for second in fragments {
            let source = format!("前{first}{second}後");
            for format in [SourceFormat::Text, SourceFormat::Markdown] {
                let chapters = parse(&source, format, true, None);
                assert_ranges(&source, &chapters);
            }
        }
    }
}
