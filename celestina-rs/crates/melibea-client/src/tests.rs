//! Tests of protocol v3 and of the v1 bytes it must leave unchanged.

use super::*;

#[test]
fn v3_suspended_message_parses() {
    let message = decode_message(
        br#"{"version":3,"message":{"type":"suspended","revision":1,"windows":[{"id":608,"app_id":"steam_app_1","title":"Game"}]}}"#,
    );
    assert_eq!(
        message,
        Ok(Message::Suspended {
            revision: 1,
            windows: vec![SuspendedWindow {
                id: 608,
                app_id: "steam_app_1".to_owned(),
                title: "Game".to_owned(),
            }],
        })
    );
}

#[test]
fn v3_toggle_encodes() {
    assert_eq!(
        encode(
            Request::ToggleSuspend { window_id: None },
            PROTOCOL_VERSION_V3
        )
        .ok(),
        Some(r#"{"version":3,"request":{"type":"toggle_suspend","window_id":null}}"#.to_owned())
    );
    assert_eq!(
        encode(
            Request::Resume {
                window_id: Some(608)
            },
            PROTOCOL_VERSION_V3
        )
        .ok(),
        Some(r#"{"version":3,"request":{"type":"resume","window_id":608}}"#.to_owned())
    );
    assert_eq!(
        encode(Request::ListSuspended, PROTOCOL_VERSION_V3).ok(),
        Some(r#"{"version":3,"request":{"type":"list_suspended"}}"#.to_owned())
    );
}

#[test]
fn v1_result_without_reason_is_byte_identical() {
    let line = br#"{"version":1,"message":{"type":"action_result","operation":"restore","requested_id":4,"window_id":4,"status":"applied"}}"#;
    let Ok(Message::ActionResult(result)) = decode_message(line) else {
        panic!("a v1 result decodes");
    };
    assert_eq!(result.reason, None);
    assert_eq!(result.operation, Operation::Restore);
    // The v1 request bytes are unchanged by v3.
    assert_eq!(
        encode_request(&ClientEnvelope::subscribe()).ok(),
        Some(b"{\"version\":1,\"request\":{\"type\":\"subscribe\"}}\n".to_vec())
    );
    // A v1 client may see a resume that did not apply in reply to a restore.
    let blocked = br#"{"version":1,"message":{"type":"action_result","operation":"resume","requested_id":608,"window_id":608,"status":"blocked","reason":"systemd: unit stays frozen"}}"#;
    let Ok(Message::ActionResult(result)) = decode_message(blocked) else {
        panic!("a v1 blocked resume decodes");
    };
    assert_eq!(result.operation, Operation::Resume);
    assert_eq!(result.status, ActionStatus::Blocked);
}

#[test]
fn blocked_reason_splits_code() {
    let reason = BlockedReason::parse("systemd: Unit app-melibea-game-1.scope failed");
    assert_eq!(reason.code, BlockedCode::Systemd);
    assert_eq!(reason.description, "Unit app-melibea-game-1.scope failed");
    assert_eq!(
        BlockedReason::parse("not_a_game: no rule").code,
        BlockedCode::NotAGame
    );
    assert_eq!(
        BlockedReason::parse("future_code").code,
        BlockedCode::Other("future_code".to_owned())
    );
}

#[test]
fn suspended_list_is_bounded() {
    let window = r#"{"id":1,"app_id":"a","title":"t"}"#;
    let windows = vec![window; MAX_WINDOWS + 1].join(",");
    let line = format!(
        r#"{{"version":3,"message":{{"type":"suspended","revision":2,"windows":[{windows}]}}}}"#
    );
    assert_eq!(
        decode_message(line.as_bytes()),
        Err(ContractError::TooManyWindows)
    );
    let mut projection = Projection::default();
    assert_eq!(
        projection.apply(Message::Suspended {
            revision: 1,
            windows: Vec::new()
        }),
        Err(ContractError::NotStateMessage)
    );
}
