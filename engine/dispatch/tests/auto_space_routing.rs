//! End-to-end wire routing for auto-space ops 47–49 and `ComposingRequest.host_cursor` (51).

mod common;

use protos::engine::{
    composing_request::Method, request, response, AppConfig, AutoSpaceArmKind, CommitRaw,
    ComposingRequest, ComposingResponse, DisarmAutoSpace, HostContextAvailability,
    HostCursorContext, IdleAutoSpaceAction, RecordExternalCommit, ResolveIdleKey, Start,
};

fn send(
    config: AppConfig,
    generation: u64,
    method: Method,
    host_cursor: Option<HostCursorContext>,
) -> ComposingResponse {
    let resp = common::roundtrip(
        config,
        generation,
        request::Payload::Composing(ComposingRequest {
            method: Some(method),
            next_word_context: None,
            host_cursor,
        }),
    );
    match resp.payload {
        Some(response::Payload::Composing(c)) => c,
        other => panic!("expected composing response, got {other:?}"),
    }
}

fn cfg(auto_space: bool, han_lo: bool) -> AppConfig {
    AppConfig {
        input_mode: "tl".to_owned(),
        auto_space_enabled: auto_space,
        han_lo_auto_space_enabled: han_lo,
        ..AppConfig::default()
    }
}

fn available_host(
    before: &str,
    after: &str,
    caret_matches_arm: bool,
    can_delete: bool,
) -> HostCursorContext {
    HostCursorContext {
        availability: HostContextAvailability::HostContextAvailable as i32,
        caret_matches_arm,
        char_before: before.to_owned(),
        char_after: after.to_owned(),
        can_delete_surrounding: can_delete,
    }
}

fn unavailable_host() -> HostCursorContext {
    HostCursorContext {
        availability: HostContextAvailability::HostContextUnavailable as i32,
        ..HostCursorContext::default()
    }
}

#[test]
fn routes_auto_space_ops_47_to_49_and_host_cursor_51() {
    let on = cfg(true, false);
    let gen = 10;

    // CommitRaw without host_cursor appends trailing space and arms RomanSpace.
    send(
        on.clone(),
        gen,
        Method::Start(Start {
            text: "gua2".to_owned(),
        }),
        None,
    );
    let committed = send(on.clone(), gen, Method::CommitRaw(CommitRaw {}), None);
    let resolution = committed.commit.expect("CommitRaw emits CommitResolution");
    assert!(resolution.appends_trailing_space);
    assert_eq!(
        resolution.next_arm(),
        AutoSpaceArmKind::AutoSpaceArmRomanSpace
    );

    // ResolveIdleKey (tag 47) + host_cursor (tag 51) swaps trailing space for "? "
    // and arms BracketSpace so a later Hanji commit keeps the space.
    let swapped = send(
        on.clone(),
        gen,
        Method::ResolveIdleKey(ResolveIdleKey {
            text: "?".to_owned(),
            is_bare_space: false,
            is_external_text: false,
        }),
        Some(available_host(" ", "", true, true)),
    );
    let idle = swapped
        .idle_auto_space
        .expect("ResolveIdleKey populates idle_auto_space");
    assert_eq!(
        idle.action(),
        IdleAutoSpaceAction::IdleAutoSpaceSwapPrecedingSpaceWithText
    );
    assert_eq!(idle.replacement_text, "? ");
    assert_eq!(idle.next_arm(), AutoSpaceArmKind::AutoSpaceArmBracketSpace);

    // CommitRaw with char_after = NBSP suppresses trailing auto-space.
    send(
        on.clone(),
        gen,
        Method::Start(Start {
            text: "gua2".to_owned(),
        }),
        None,
    );
    let suppressed = send(
        on,
        gen,
        Method::CommitRaw(CommitRaw {}),
        Some(available_host("", "\u{00A0}", false, true)),
    );
    let suppressed_res = suppressed.commit.expect("CommitRaw emits CommitResolution");
    assert!(!suppressed_res.appends_trailing_space);
    assert_eq!(
        suppressed_res.next_arm(),
        AutoSpaceArmKind::AutoSpaceArmNone
    );

    // RecordExternalCommit (tag 49) arms BareHanji so Han-Lo external text prepends
    // when host context is unavailable.
    let han_lo = cfg(true, true);
    send(
        han_lo.clone(),
        gen,
        Method::RecordExternalCommit(RecordExternalCommit {
            text: "我".to_owned(),
        }),
        None,
    );
    let prepended = send(
        han_lo.clone(),
        gen,
        Method::ResolveIdleKey(ResolveIdleKey {
            text: "hello".to_owned(),
            is_bare_space: false,
            is_external_text: true,
        }),
        Some(unavailable_host()),
    );
    let prepend_res = prepended
        .idle_auto_space
        .expect("ResolveIdleKey populates idle_auto_space");
    assert_eq!(
        prepend_res.action(),
        IdleAutoSpaceAction::IdleAutoSpacePrependLeadingSpaceToText
    );
    assert_eq!(prepend_res.replacement_text, " hello");

    // DisarmAutoSpace (tag 48) clears BareHanji so the same idle key does nothing.
    send(
        han_lo.clone(),
        gen,
        Method::RecordExternalCommit(RecordExternalCommit {
            text: "我".to_owned(),
        }),
        None,
    );
    send(
        han_lo.clone(),
        gen,
        Method::DisarmAutoSpace(DisarmAutoSpace {}),
        None,
    );
    let disarmed = send(
        han_lo,
        gen,
        Method::ResolveIdleKey(ResolveIdleKey {
            text: "hello".to_owned(),
            is_bare_space: false,
            is_external_text: true,
        }),
        Some(unavailable_host()),
    );
    let disarmed_res = disarmed
        .idle_auto_space
        .expect("ResolveIdleKey populates idle_auto_space");
    assert_eq!(
        disarmed_res.action(),
        IdleAutoSpaceAction::IdleAutoSpaceNone
    );
    assert!(disarmed_res.replacement_text.is_empty());
}
