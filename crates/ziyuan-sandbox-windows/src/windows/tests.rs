use super::*;

#[test]
fn profile_cleanup_retries_transient_sharing_and_delayed_removal() {
    let mut results = [
        HRESULT_ERROR_SHARING_VIOLATION,
        HRESULT_ERROR_DIR_NOT_EMPTY,
        0,
    ]
    .into_iter();
    let mut exists = [true, false].into_iter();
    let mut slept = Vec::new();
    cleanup_profile_with_retries(
        || results.next().unwrap(),
        || Ok(exists.next().unwrap()),
        &[10, 20, 30, 40],
        |d| slept.push(d.as_millis() as u64),
    )
    .unwrap();
    assert_eq!(slept, vec![10, 20, 30]);
}

#[test]
fn profile_cleanup_handles_retry_not_found_after_partial_delete_only() {
    let mut results = [
        HRESULT_ERROR_SHARING_VIOLATION,
        HRESULT_ERROR_FILE_NOT_FOUND,
    ]
    .into_iter();
    let mut slept = Vec::new();
    cleanup_profile_with_retries(
        || results.next().unwrap(),
        || Ok(false),
        &[10, 20],
        |d| slept.push(d.as_millis() as u64),
    )
    .unwrap();
    assert_eq!(slept, vec![10]);

    let err = cleanup_profile_with_retries(
        || HRESULT_ERROR_FILE_NOT_FOUND,
        || Ok(false),
        &[10, 20],
        |_| panic!("must not sleep on initial NOT_FOUND"),
    )
    .unwrap_err();
    assert!(err.to_string().contains("0x80070002"), "{err}");
}

#[test]
fn profile_cleanup_fails_fast_on_non_transient_and_caps_leftover_storage() {
    let non_transient = 0x8007_0057u32 as i32; // E_INVALIDARG
    let err = cleanup_profile_with_retries(
        || non_transient,
        || Ok(false),
        &[10, 20],
        |_| panic!("must not sleep on E_INVALIDARG"),
    )
    .unwrap_err();
    assert!(err.to_string().contains("0x80070057"), "{err}");

    let mut calls = 0;
    let mut slept = Vec::new();
    let err = cleanup_profile_with_retries(
        || {
            calls += 1;
            0
        },
        || Ok(true),
        &[10, 20],
        |d| slept.push(d.as_millis() as u64),
    )
    .unwrap_err();
    assert_eq!(calls, 1);
    assert_eq!(slept, vec![10, 20]);
    assert!(err.to_string().contains("profile storage remains"), "{err}");
}
