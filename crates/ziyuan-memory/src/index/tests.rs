use super::*;
use crate::embed::EmbeddingProvider as _;
use crate::local::LocalProvider;
use crate::record::{Digests, EmbeddingSignature, Origin, Text, workspace_id_from_canonical_text};

fn signature() -> ModelSignature {
    LocalProvider::new().signature().clone()
}

fn watermark() -> Watermark {
    Watermark {
        events: 12,
        history_sha256: sha256_hex(b"history"),
        history_bytes: 4096,
        generation: 8,
    }
}

fn record(project: &str, paragraph: &str) -> MemoryRecord {
    let signature = signature();
    MemoryRecord {
        identity: Identity {
            workspace_id: workspace_id_from_canonical_text("D:/novels/demo").unwrap(),
            project: project.into(),
            chapter: "c0001".into(),
            block: "c0001-b0001".into(),
            paragraph: paragraph.into(),
        },
        source_language: "ja".into(),
        target_language: "zh".into(),
        content_type: "paragraph".into(),
        source: Text::new(format!("原文 {project} {paragraph}")),
        target: Text::new(format!("译文 {project} {paragraph}")),
        digests: Digests {
            block_source_sha256: sha256_hex(b"block-source"),
            block_target_sha256: sha256_hex(b"block-target"),
        },
        origin: Origin {
            finalized_events: vec![3],
            translation_hash: sha256_hex(b"zh.json"),
            context_version: 2,
            zhupi_version: 1,
            human: None,
        },
        embedding: EmbeddingSignature {
            provider: signature.provider,
            model: signature.model,
            revision: signature.revision,
            dim: signature.dim,
            metric: signature.metric,
            input_sha256: sha256_hex(b"input"),
        },
        watermark: watermark(),
    }
}

fn index() -> MemoryIndex {
    paired(vec![
        record("p0001", "c0001-p0001"),
        record("p0001", "c0001-p0002"),
    ])
}

fn paired(records: Vec<MemoryRecord>) -> MemoryIndex {
    let vectors = records
        .iter()
        .map(|record| {
            let mut vector = vec![0.0; signature().dim];
            vector[0] = record
                .identity
                .project
                .bytes()
                .fold(0u8, |acc, byte| acc.wrapping_add(byte)) as f32;
            vector[1] = 1.0;
            vector
        })
        .collect();
    MemoryIndex {
        format_version: FORMAT_VERSION,
        signature: signature(),
        watermark: watermark(),
        records,
        vectors,
    }
}

fn blank_vectors(count: usize) -> Vec<Vec<f32>> {
    vec![vec![0.0; signature().dim]; count]
}

fn good_integrity(records: &[MemoryRecord]) -> Integrity {
    Integrity {
        count: records.len(),
        sha256: sha256_hex(&integrity_bytes(records, &blank_vectors(records.len())).unwrap()),
    }
}

/// 按任意字段拼一份信封字节：用来造「摘要自洽但内容不对」的索引。
fn envelope_bytes(
    format_version: u64,
    signature: &ModelSignature,
    watermark: &Watermark,
    records: &[MemoryRecord],
    integrity: Integrity,
) -> Vec<u8> {
    let vectors = blank_vectors(records.len());
    serde_json::to_vec(&Envelope {
        format_version,
        signature,
        watermark,
        records,
        vectors: &vectors,
        integrity,
    })
    .unwrap()
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ziyuan-memory-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn index_round_trips_through_encode_and_decode() {
    let index = index();
    let bytes = index.encode().unwrap();
    let decoded = MemoryIndex::decode(&bytes).unwrap();
    assert_eq!(decoded, index);
    // 末尾换行与美观排版是仓库惯例，便于人读与 diff。
    assert_eq!(bytes.last(), Some(&b'\n'));
    assert!(
        bytes.starts_with(b"{\n"),
        "{}",
        String::from_utf8_lossy(&bytes)
    );
}

#[test]
fn decode_rejects_a_newer_format_version() {
    let index = index();
    let bytes = envelope_bytes(
        FORMAT_VERSION + 1,
        &index.signature,
        &index.watermark,
        &index.records,
        good_integrity(&index.records),
    );
    assert_eq!(
        MemoryIndex::decode(&bytes),
        Err(MemoryError::Newer {
            found: FORMAT_VERSION + 1,
            supported: FORMAT_VERSION
        })
    );
}

#[test]
fn decode_rejects_integrity_count_mismatch() {
    let index = index();
    let mut integrity = good_integrity(&index.records);
    integrity.count += 1;
    let bytes = envelope_bytes(
        FORMAT_VERSION,
        &index.signature,
        &index.watermark,
        &index.records,
        integrity,
    );
    match MemoryIndex::decode(&bytes) {
        Err(MemoryError::Corrupt(reason)) => assert!(reason.contains("count"), "{reason}"),
        other => panic!("预期条数不符，得到 {other:?}"),
    }
}

#[test]
fn decode_rejects_integrity_digest_mismatch() {
    let index = index();
    let mut records = index.records.clone();
    // 摘要算好之后再改一条记录的内容：字节变了，摘要却还是旧的。
    let integrity = good_integrity(&records);
    records[0].source.text.push('。');
    let bytes = envelope_bytes(
        FORMAT_VERSION,
        &index.signature,
        &index.watermark,
        &records,
        integrity,
    );
    match MemoryIndex::decode(&bytes) {
        Err(MemoryError::Corrupt(reason)) => {
            assert!(reason.contains("integrity.sha256"), "{reason}");
        }
        other => panic!("预期摘要不符，得到 {other:?}"),
    }
}

#[test]
fn decode_rejects_a_record_whose_signature_differs_from_the_envelope() {
    let index = index();
    let mut records = index.records.clone();
    records[1].embedding.provider = "remote".into();
    let bytes = envelope_bytes(
        FORMAT_VERSION,
        &index.signature,
        &index.watermark,
        &records,
        good_integrity(&records),
    );
    match MemoryIndex::decode(&bytes) {
        Err(MemoryError::Corrupt(reason)) => {
            // 须点名是哪一条记录，且不回显任何正文。
            assert!(
                reason.contains("p0001/c0001/c0001-b0001/c0001-p0002"),
                "{reason}"
            );
            assert!(reason.contains("嵌入签名"), "{reason}");
            assert!(!reason.contains("原文"), "{reason}");
        }
        other => panic!("预期签名不符，得到 {other:?}"),
    }
}

#[test]
fn decode_rejects_a_record_whose_watermark_differs_from_the_envelope() {
    let index = index();
    let mut records = index.records.clone();
    records[0].watermark.generation += 2;
    let bytes = envelope_bytes(
        FORMAT_VERSION,
        &index.signature,
        &index.watermark,
        &records,
        good_integrity(&records),
    );
    match MemoryIndex::decode(&bytes) {
        Err(MemoryError::Corrupt(reason)) => {
            assert!(reason.contains("c0001-p0001"), "{reason}");
            assert!(reason.contains("水位"), "{reason}");
        }
        other => panic!("预期水位不符，得到 {other:?}"),
    }
}

#[test]
fn decode_rejects_a_record_failing_validation() {
    let index = index();
    let mut records = index.records.clone();
    records[0].embedding.dim = 0;
    let bytes = envelope_bytes(
        FORMAT_VERSION,
        &index.signature,
        &index.watermark,
        &records,
        good_integrity(&records),
    );
    match MemoryIndex::decode(&bytes) {
        Err(MemoryError::Corrupt(reason)) => {
            assert!(reason.contains("格式不合规"), "{reason}");
            assert!(reason.contains("embedding.dim"), "{reason}");
        }
        other => panic!("预期记录不合格式，得到 {other:?}"),
    }
}

#[test]
fn decode_rejects_an_envelope_signature_without_a_model() {
    let index = index();
    let mut signature = index.signature.clone();
    signature.dim = 0;
    let bytes = envelope_bytes(
        FORMAT_VERSION,
        &signature,
        &index.watermark,
        &[],
        Integrity {
            count: 0,
            sha256: sha256_hex(&canonical_record_bytes(&[]).unwrap()),
        },
    );
    match MemoryIndex::decode(&bytes) {
        Err(MemoryError::Corrupt(reason)) => assert!(reason.contains("dim"), "{reason}"),
        other => panic!("预期信封签名不合法，得到 {other:?}"),
    }
}

/// 排序是格式的一部分：乱序交进来，编出的字节按身份升序，解码保持该顺序。
#[test]
fn encode_sorts_records_by_identity() {
    let shuffled = paired(vec![
        record("p0003", "c0001-p0001"),
        record("p0001", "c0001-p0002"),
        record("p0002", "c0001-p0001"),
        record("p0001", "c0001-p0001"),
    ]);
    let sorted = paired(vec![
        record("p0001", "c0001-p0001"),
        record("p0001", "c0001-p0002"),
        record("p0002", "c0001-p0001"),
        record("p0003", "c0001-p0001"),
    ]);
    // 与交入顺序无关：两串字节完全相同。
    assert_eq!(shuffled.encode().unwrap(), sorted.encode().unwrap());

    let value: serde_json::Value = serde_json::from_slice(&shuffled.encode().unwrap()).unwrap();
    let projects: Vec<&str> = value["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|record| record["identity"]["project"].as_str().unwrap())
        .collect();
    assert_eq!(projects, ["p0001", "p0001", "p0002", "p0003"]);

    let decoded = MemoryIndex::decode(&shuffled.encode().unwrap()).unwrap();
    let ids: Vec<(&str, &str)> = decoded
        .records
        .iter()
        .map(|record| {
            (
                record.identity.project.as_str(),
                record.identity.paragraph.as_str(),
            )
        })
        .collect();
    assert_eq!(
        ids,
        [
            ("p0001", "c0001-p0001"),
            ("p0001", "c0001-p0002"),
            ("p0002", "c0001-p0001"),
            ("p0003", "c0001-p0001"),
        ]
    );
}

#[test]
fn load_returns_none_when_absent() {
    let dir = temp_dir("absent");
    assert_eq!(MemoryIndex::load(&dir).unwrap(), None);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn publish_then_load_round_trips() {
    let dir = temp_dir("publish");
    let index = index();
    let path = index.publish(&dir).unwrap();
    assert_eq!(path, index_path(&dir));
    assert!(path.ends_with(Path::new(".ziyuan").join("memory").join("index.json")));
    assert_eq!(MemoryIndex::load(&dir).unwrap(), Some(index));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn publish_leaves_no_temp_files() {
    let dir = temp_dir("no-temp");
    let index = index();
    let path = index.publish(&dir).unwrap();
    // 再发布一次：覆盖成功，也不该留临时文件。
    index.publish(&dir).unwrap();
    let mut names: Vec<String> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, [LOCK_FILE.to_string(), INDEX_FILE.to_string()]);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn corrupt_file_on_disk_makes_load_error_rather_than_reset() {
    let dir = temp_dir("corrupt");
    let path = index_path(&dir);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let garbage = b"{\"format_version\": 1, \"records\": [";
    fs::write(&path, garbage).unwrap();
    match MemoryIndex::load(&dir) {
        Err(MemoryError::Corrupt(reason)) => assert!(reason.contains("无法解码"), "{reason}"),
        other => panic!("预期损坏报错，得到 {other:?}"),
    }
    // 绝不「重置为空后假装最新」：文件原样留在原处。
    assert_eq!(fs::read(&path).unwrap(), garbage);
    fs::remove_dir_all(dir).unwrap();
}

/// 摘要算在记录数组的紧凑编码上，与信封的美观排版无关。
#[test]
fn integrity_digest_covers_the_compact_record_array() {
    let index = index();
    let text = String::from_utf8(index.encode().unwrap()).unwrap();
    let records = sorted_records(&index.records).unwrap();
    let order = record_order(&index.records).unwrap();
    let vectors: Vec<_> = order
        .iter()
        .map(|position| index.vectors[*position].clone())
        .collect();
    let expected = sha256_hex(&integrity_bytes(&records, &vectors).unwrap());
    assert!(
        text.contains(&format!("\"sha256\": \"{expected}\"")),
        "{text}"
    );
    assert!(text.contains(&format!("\"count\": {}", index.records.len())));
}

/// 能够真正考验「顺序」这一关的只有一种文件：记录乱序，但 `integrity.sha256`
/// 按规范顺序重算过。这样摘要对得上，只剩顺序本身可查。
///
/// 摘要算在排序后的字节上，所以它**看不见**顺序；把顺序核对删掉，这条用例就会
/// 读到一份乱序的对象而不是报损坏。
#[test]
fn decode_rejects_records_out_of_canonical_order_even_when_the_digest_matches() {
    let index = index();
    let mut records = index.records.clone();
    records.reverse();
    // 摘要仍按排序后的字节算：文件乱序，摘要却自洽。
    let bytes = envelope_bytes(
        FORMAT_VERSION,
        &index.signature,
        &index.watermark,
        &records,
        good_integrity(&records),
    );
    match MemoryIndex::decode(&bytes) {
        Err(MemoryError::Corrupt(reason)) => {
            assert!(reason.contains("未按规范顺序排列"), "{reason}");
        }
        other => panic!("预期乱序被拒，得到 {other:?}"),
    }
}

/// 乱序且摘要按「没排序的字节」算过：这一份死在摘要上，报的是摘要不符而不是顺序。
///
/// 摘要若按规范顺序重算就与顺序无关了（见上一条用例），所以这里刻意用错误写法
/// ——直接哈希文件里那串乱序数组——来造一份「摘要自洽但内容不对」的文件。
#[test]
fn decode_rejects_a_shuffle_with_a_stale_digest() {
    let index = index();
    let mut records = index.records.clone();
    records.reverse();
    let naive = Integrity {
        count: records.len(),
        sha256: sha256_hex(&serde_json::to_vec(&records).unwrap()),
    };
    let bytes = envelope_bytes(
        FORMAT_VERSION,
        &index.signature,
        &index.watermark,
        &records,
        naive,
    );
    match MemoryIndex::decode(&bytes) {
        Err(MemoryError::Corrupt(reason)) => {
            assert!(reason.contains("integrity.sha256"), "{reason}");
        }
        other => panic!("预期摘要不符，得到 {other:?}"),
    }
}

/// 同一身份两条记录：内容不同，靠稳定排序就会按输入顺序编出去。重新定稿是**换掉**
/// 现行版本，所以这种输入本身就是错的，编码阶段就该拒收。
#[test]
fn encode_rejects_duplicate_identities() {
    let mut restated = record("p0001", "c0001-p0001");
    restated.target = Text::new("重新定稿后的另一版译文");
    let duplicate = MemoryIndex {
        records: vec![record("p0001", "c0001-p0001"), restated],
        ..index()
    };
    match duplicate.encode() {
        Err(MemoryError::Invalid(reason)) => {
            assert!(reason.contains("同一段落只能有一条"), "{reason}");
            // 点名是哪一段，且不回显任何正文。
            assert!(
                reason.contains("p0001/c0001/c0001-b0001/c0001-p0001"),
                "{reason}"
            );
            assert!(!reason.contains("译文"), "{reason}");
        }
        other => panic!("预期重复身份被拒，得到 {other:?}"),
    }
}

/// 与 `encode` 对称：一份**顺序规范、摘要配平**的重复身份文件也必须拒收。
///
/// 只守编码端不够——索引能从磁盘读回来，旧版紫垣或手写的文件照样会把
/// 「旧译文 + 新译文」一起送到检索面前，而排序是全序，它们会排得整整齐齐。
#[test]
fn decode_rejects_duplicate_identities_in_canonical_order() {
    let mut restated = record("p0001", "c0001-p0001");
    restated.target = Text::new("重新定稿后的另一版译文");
    // 先排成规范顺序：这样顺序关能过，剩下的唯一问题就是重复身份。
    let records = sorted_records(&[record("p0001", "c0001-p0001"), restated]).unwrap();
    let index = index();
    let bytes = envelope_bytes(
        FORMAT_VERSION,
        &index.signature,
        &index.watermark,
        &records,
        good_integrity(&records),
    );
    match MemoryIndex::decode(&bytes) {
        Err(MemoryError::Corrupt(reason)) => {
            assert!(reason.contains("同一段落只能有一条"), "{reason}");
            assert!(
                reason.contains("p0001/c0001/c0001-b0001/c0001-p0001"),
                "{reason}"
            );
            assert!(!reason.contains("译文"), "{reason}");
        }
        other => panic!("预期重复身份被拒，得到 {other:?}"),
    }
}

#[test]
fn decode_rejects_a_version_two_file_without_vectors() {
    let dir = temp_dir("v2-index");
    let path = index_path(&dir);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let bytes = br#"{"format_version":2,"signature":{"provider":"local","model":"char-hash-v1","revision":"1","dim":256,"metric":"cosine"},"records":[]}"#;
    fs::write(&path, bytes).unwrap();
    match MemoryIndex::load(&dir) {
        Err(MemoryError::Corrupt(reason)) => {
            assert!(reason.contains("索引格式过旧，请重建"), "{reason}");
            assert!(!reason.contains("vectors"), "{reason}");
            assert!(!reason.contains("missing field"), "{reason}");
        }
        other => panic!("预期旧索引请重建，得到 {other:?}"),
    }
    assert_eq!(fs::read(&path).unwrap(), bytes);
    fs::remove_dir_all(dir).unwrap();
}

/// 格式 0 从来不存在：显式拒收，而不是让它顺着「不比 1 新」被放进来。
#[test]
fn decode_rejects_format_version_zero() {
    let index = paired(Vec::new());
    let bytes = envelope_bytes(
        0,
        &index.signature,
        &index.watermark,
        &[],
        good_integrity(&[]),
    );
    match MemoryIndex::decode(&bytes) {
        Err(MemoryError::Corrupt(reason)) => {
            assert!(reason.contains("索引格式 0 不受支持"), "{reason}");
        }
        other => panic!("预期格式 0 被拒，得到 {other:?}"),
    }
}

/// 空索引是合法的：签名有效、`records: []`、`count: 0`。刚建库、还没有任何定稿时就是这个形态，
/// 不能把它当成损坏。
#[test]
fn decode_accepts_a_valid_empty_index() {
    let index = paired(Vec::new());
    let bytes = index.encode().unwrap();
    let decoded = MemoryIndex::decode(&bytes).unwrap();
    assert_eq!(decoded, index);
    assert!(decoded.records.is_empty());
}

/// 字节同一性：解码再编码必须逐字节相同。这条钉住「读出来的对象就是规范形态」——
/// 任何一处顺序、排版或字段序列化不唯一，都会在这里露出来。
///
/// 向量是 `f32`。本用例只用能稳定往返的有限值；任意浮点不能指望逐字节相同。
#[test]
fn encode_is_byte_identical_after_a_decode_round_trip() {
    let index = paired(vec![
        record("p0002", "c0001-p0001"),
        record("p0001", "c0001-p0002"),
        record("p0001", "c0001-p0001"),
    ]);
    let first = index.encode().unwrap();
    let second = MemoryIndex::decode(&first).unwrap().encode().unwrap();
    assert_eq!(first, second);
    // 解码出来的对象是规范顺序；与交入顺序无关，编码结果仍是同一串字节。
    assert_eq!(
        MemoryIndex::decode(&second).unwrap().encode().unwrap(),
        first
    );
}

/// 覆盖一份已经损坏的 `index.json` 是**约定的行为**：索引是派生数据，
/// 重建就该把坏文件整个换掉，而不是让 `status` 永远卡在「损坏」。
#[test]
fn publish_over_a_corrupt_index_overwrites_it() {
    let dir = temp_dir("overwrite-corrupt");
    let path = index_path(&dir);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"{\"format_version\": 1, \"records\": [").unwrap();
    assert!(MemoryIndex::load(&dir).is_err());

    let index = index();
    index.publish(&dir).unwrap();
    assert_eq!(MemoryIndex::load(&dir).unwrap(), Some(index));
    fs::remove_dir_all(dir).unwrap();
}

/// 编码失败（记录不合规）时不该留下一个空的 `memory/`：那会让人以为「建过，只是空的」。
#[test]
fn publish_creates_no_directory_when_encoding_fails() {
    let dir = temp_dir("no-dir-on-failure");
    let mut broken = record("p0001", "c0001-p0001");
    broken.source = Text::new("");
    let index = paired(vec![broken]);
    assert!(index.publish(&dir).is_err());
    assert!(!memory_dir(&dir).exists());
    fs::remove_dir_all(dir).unwrap();
}

/// 水位一动没动：照常发布，且读取器确实被调用了一次。
#[test]
fn publish_checked_publishes_when_the_watermark_did_not_move() {
    let dir = temp_dir("publish-checked-ok");
    let index = index();
    let calls = std::cell::Cell::new(0);
    let expected = index.watermark.clone();
    let reader = || {
        calls.set(calls.get() + 1);
        Ok(expected.clone())
    };
    let path = index.publish_checked(&dir, &reader).unwrap();
    assert_eq!(path, index_path(&dir));
    assert_eq!(calls.get(), 1, "注入的读取器必须真的被调用");
    assert_eq!(MemoryIndex::load(&dir).unwrap(), Some(index));
    fs::remove_dir_all(dir).unwrap();
}

/// 构建开始时记的是 12 条事件，发布前重读变成 13 条：`Stale`，
/// 且磁盘上原有的索引一字不动。
#[test]
fn publish_checked_refuses_when_events_drifted_and_leaves_the_old_index() {
    let dir = temp_dir("publish-checked-events");
    let old = index();
    old.publish(&dir).unwrap();
    let before = fs::read(index_path(&dir)).unwrap();

    // 建库期间事件簿又多了事件：索引里记的仍是 12。
    let mut moved = old.watermark.clone();
    moved.events += 1;
    let reader = || Ok(moved.clone());

    let newer = paired(vec![record("p0009", "c0001-p0009")]);
    match newer.publish_checked(&dir, &reader) {
        Err(MemoryError::Stale { reason }) => {
            assert!(reason.contains("events 12→13"), "{reason}");
        }
        other => panic!("预期资料漂移被拒，得到 {other:?}"),
    }
    assert_eq!(
        fs::read(index_path(&dir)).unwrap(),
        before,
        "旧索引不该被动过"
    );
    assert_eq!(MemoryIndex::load(&dir).unwrap(), Some(old));
    fs::remove_dir_all(dir).unwrap();
}

/// 事件条数与字节数都没变、只有历史摘要变了（同一位置换了内容）：同样 `Stale`。
#[test]
fn publish_checked_refuses_when_the_history_digest_drifted() {
    let dir = temp_dir("publish-checked-digest");
    let index = index();
    let mut drifted = index.watermark.clone();
    drifted.history_sha256 = sha256_hex(b"rewritten history");
    let reader = || Ok(drifted.clone());

    match index.publish_checked(&dir, &reader) {
        Err(MemoryError::Stale { reason }) => {
            assert!(reason.contains("history_sha256 由 "), "{reason}");
            assert!(
                !reason.contains(&index.watermark.history_sha256),
                "{reason}"
            );
        }
        other => panic!("预期摘要漂移被拒，得到 {other:?}"),
    }
    assert!(!index_path(&dir).exists(), "拒绝发布就该一个字节都不写");
    fs::remove_dir_all(dir).unwrap();
}

/// 两端任一端有未收尾的受管写入：报 `RecoveryPending` 而不是 `Stale`，
/// 并带上世代号，好让人直接去 `text recovery status` 对着看。
#[test]
fn publish_checked_reports_unfinished_writes_at_either_end() {
    let dir = temp_dir("publish-checked-generation");

    let mut odd_before = paired(vec![record("p0001", "c0001-p0001")]);
    odd_before.watermark.generation = 9;
    for record in &mut odd_before.records {
        record.watermark = odd_before.watermark.clone();
    }
    let steady = odd_before.watermark.clone();
    let reader = || Ok(steady.clone());
    assert_eq!(
        odd_before.publish_checked(&dir, &reader),
        Err(MemoryError::RecoveryPending { generation: 9 })
    );

    let even = paired(vec![record("p0001", "c0001-p0001")]);
    let mut odd_after = even.watermark.clone();
    odd_after.generation = 11;
    let reader = || Ok(odd_after.clone());
    assert_eq!(
        even.publish_checked(&dir, &reader),
        Err(MemoryError::RecoveryPending { generation: 11 })
    );

    assert!(!index_path(&dir).exists(), "拒绝发布就该一个字节都不写");
    fs::remove_dir_all(dir).unwrap();
}

/// 消息里不能出现路径。逐个走**真实的构造点**，而不是拿手写的字符串比对：
/// 锁超时一支要真等到超时，`From<io::Error>` 一支要真去碰一个不存在的路径。
#[test]
fn lock_timeout_and_io_errors_name_no_path() {
    fn assert_no_separators(message: &str) {
        assert!(!message.contains('/'), "{message}");
        assert!(!message.contains('\\'), "{message}");
    }

    let dir = temp_dir("no-path");
    // 一支：同目录再进一次，必须等满超时才失败（Windows 与 unix 的锁都是按句柄冲突）。
    let held = DirLock::acquire(&dir).unwrap();
    match DirLock::acquire(&dir) {
        Err(MemoryError::Io { reason }) => {
            assert_no_separators(&reason);
            assert!(reason.contains("被另一个紫垣进程占用"), "{reason}");
            assert!(
                reason.contains(&LOCK_TIMEOUT.as_secs().to_string()),
                "{reason}"
            );
        }
        Ok(_) => panic!("预期锁超时，却在另一支还持有锁时又拿到了锁"),
        Err(other) => panic!("预期锁超时，得到错误 {other}"),
    }
    drop(held);

    // 另一支：`From<io::Error>`——读一个不存在的目录下的索引文件。
    let missing =
        MemoryError::from(fs::read(dir.join("missing-dir").join(INDEX_FILE)).unwrap_err());
    assert!(matches!(missing, MemoryError::Io { .. }), "{missing:?}");
    assert_no_separators(&missing.to_string());
    fs::remove_dir_all(dir).unwrap();
}
