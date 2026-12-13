use super::{format_block_status_line, format_context_diff_header};
use ziyuan_app::translation::materials::MaterialDiff;
use ziyuan_app::translation::{BlockState, BlockStatus};

#[test]
fn formats_context_diff_and_status_without_debug_dumps() {
    let none_diff = MaterialDiff {
        project: "p".into(),
        draft_revision: "rev-1".into(),
        approved_version: None,
        approved_versions: vec![],
        legacy_production: false,
        terms: vec![],
        persons: vec![],
    };
    assert_eq!(
        format_context_diff_header(&none_diff),
        "草稿 rev-1 · 尚未批准"
    );

    let some_diff = MaterialDiff {
        approved_version: Some(2),
        approved_versions: vec![1, 2],
        legacy_production: true,
        ..none_diff
    };
    assert_eq!(
        format_context_diff_header(&some_diff),
        "草稿 rev-1 · 已批准 v2（共 2 版） · 生产仍是旧数组，结构对比不可用"
    );

    let status = BlockStatus {
        chapter: "c0001".into(),
        block: "c0001-b0001".into(),
        state: BlockState::NotStarted,
        tasks: vec![3, 7],
        note: None,
    };
    assert_eq!(
        format_block_status_line(&status),
        "c0001 / c0001-b0001：未开始，诏令 #3、#7"
    );

    let empty_tasks = BlockStatus {
        tasks: vec![],
        ..status
    };
    assert_eq!(
        format_block_status_line(&empty_tasks),
        "c0001 / c0001-b0001：未开始，诏令 无"
    );
}
