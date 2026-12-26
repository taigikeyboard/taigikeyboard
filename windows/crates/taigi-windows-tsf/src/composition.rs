//! The composition as TSF sees it: one `ITfComposition` per context, edited
//! only inside a synchronous edit session. [`CompositionEditor`] is the
//! `ComposingEffectExecutor` for one session — the engine says WHAT happens
//! to the document (`Effect`), this says HOW, in TSF terms (rakukan
//! `on_compose.rs`; khiin `composition_mgr.rs`). The effect contract is
//! desktop-core's (`ComposingEffectExecutor`,
//! `desktop/crates/taigi-desktop-core/src/composing/manager.rs`); the TSF
//! binding is this file's own: the preedit lives in the composition until
//! commit; a commit is ONE `SetText` + selection + `EndComposition`; the
//! selection is placed BEFORE `EndComposition` (rakukan Fix3: after it the
//! host resets the caret).

use crate::com_out_buffer;
use crate::edit_session::EditCookie;
use crate::wide::to_wide;
use std::mem::ManuallyDrop;
use taigi_desktop_core::composing::ComposingEffectExecutor;
use taigi_desktop_core::engine::{Effect, HostContextAvailability, HostCursorContext};
use windows::core::{Error, IUnknown, Interface, Result, BOOL};
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::{VariantClear, VARIANT, VT_I4, VT_UNKNOWN};
use windows::Win32::UI::TextServices::{
    ITfComposition, ITfCompositionSink, ITfContext, ITfContextComposition, ITfInputScope,
    ITfInsertAtSelection, ITfRange, TfActiveSelEnd, TfAnchor, GUID_PROP_ATTRIBUTE,
    GUID_PROP_INPUTSCOPE, INSERT_TEXT_AT_SELECTION_FLAGS, IS_PASSWORD, TF_AE_NONE, TF_ANCHOR_END,
    TF_ANCHOR_START, TF_GRAVITY_BACKWARD, TF_IAS_QUERYONLY, TF_SELECTION, TF_SELECTIONSTYLE,
    TS_SD_READONLY,
};

/// Returns true when `unit` is ASCII space (`' '`) or an own-armed NBSP (`U+00A0`).
fn is_armed_space_utf16(unit: u16) -> bool {
    unit == u16::from(b' ') || unit == 0x00A0
}

/// Promotes a trailing NBSP (`\u{00A0}`) to ASCII `' '` only when the armed
/// `ITfRange` matches the live caret/composition start.
fn normalize_armed_char_before(char_before: String, caret_matches_arm: bool) -> String {
    if caret_matches_arm && char_before == "\u{00A0}" {
        " ".to_owned()
    } else {
        char_before
    }
}

/// A `TF_SELECTION` collapsed on `range` — how every edit here leaves the
/// caret: after what was just written, or where the engine put it inside
/// the composition (`select_caret`).
fn collapsed_selection(range: ITfRange) -> TF_SELECTION {
    TF_SELECTION {
        range: ManuallyDrop::new(Some(range)),
        style: TF_SELECTIONSTYLE {
            ase: TfActiveSelEnd(TF_AE_NONE.0),
            fInterimChar: BOOL(0),
        },
    }
}

/// Places the caret at the END of `range`.
unsafe fn select_end_of(context: &ITfContext, ec: EditCookie, range: &ITfRange) -> Result<()> {
    let caret = range.Clone()?;
    caret.Collapse(ec, TF_ANCHOR_END)?;
    select(context, ec, caret)
}

/// Makes the already-collapsed `caret` the host's selection.
unsafe fn select(context: &ITfContext, ec: EditCookie, caret: ITfRange) -> Result<()> {
    let selection = collapsed_selection(caret);
    let outcome = context.SetSelection(ec, std::slice::from_ref(&selection));
    // The struct's ManuallyDrop range is ours to release.
    drop(ManuallyDrop::into_inner(selection.range));
    outcome
}

/// Places the caret `caret_utf16` code units into `range`, which holds
/// `text_utf16` units — where the engine says it is (`Preedit.caret_utf16`):
/// the end unless the user stepped it back (`MoveCaret`). Clone, collapse
/// at the start, shift the end anchor forward, collapse there, select — the
/// shape khiin-rs (`windows/ime/src/tip/composition_mgr.rs:168-184`) and
/// KeyKey41 (`StateEditSession.cpp:286-305`) both use.
///
/// `ITfRange::ShiftEnd` (msctf.h, MS Learn, read 2026-09-09) reports how far
/// the anchor really moved and stops at a region boundary. A caret past the
/// text, or a shift that came up short, is an error rather than a nearer
/// caret: the host's selection would then disagree with the engine's caret
/// and the next character would land somewhere the user did not see, so
/// the session's failure path (abandon the composition) is the honest
/// answer.
unsafe fn select_caret(
    context: &ITfContext,
    ec: EditCookie,
    range: &ITfRange,
    caret_utf16: u32,
    text_utf16: usize,
) -> Result<()> {
    let requested = usize::try_from(caret_utf16)
        .ok()
        .filter(|caret| *caret <= text_utf16)
        .and_then(|caret| i32::try_from(caret).ok())
        .ok_or_else(|| Error::new(E_INVALIDARG, "composition caret outside the preedit"))?;
    let caret = range.Clone()?;
    caret.Collapse(ec, TF_ANCHOR_START)?;
    let mut shifted = 0i32;
    caret.ShiftEnd(ec, requested, &mut shifted, std::ptr::null())?;
    if shifted != requested {
        log::debug!("composition.caret_shift_short requested={requested} shifted={shifted}");
        return Err(Error::new(
            E_FAIL,
            "composition caret stopped at a region boundary",
        ));
    }
    caret.Collapse(ec, TF_ANCHOR_END)?;
    select(context, ec, caret)
}

/// The caret's own range (a clone of the selection, collapsed at its end),
/// or `None` when the host reports no selection.
unsafe fn caret_range(context: &ITfContext, ec: EditCookie) -> Option<ITfRange> {
    let range = com_out_buffer::default_selection_range(context, ec)?;
    let caret = range.Clone().ok()?;
    caret.Collapse(ec, TF_ANCHOR_END).ok()?;
    drop(range);
    Some(caret)
}

/// Combining diacritical marks and variation selectors that stay attached to
/// the preceding base scalar (mirroring `taigi-desktop-core::session::state`).
fn is_combining_mark(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FE20}'..='\u{FE2F}'
            | '\u{E0100}'..='\u{E01EF}'
    )
}

/// Whether the context refuses writes right now (`TS_SD_READONLY`): no
/// session is even requested for one.
pub fn is_read_only(context: &ITfContext) -> bool {
    // SAFETY: a status query on the live context.
    unsafe { context.GetStatus() }.is_ok_and(|status| status.dwDynamicFlags & TS_SD_READONLY != 0)
}

/// Whether the caret sits in a password field (`GUID_PROP_INPUTSCOPE`
/// carrying `IS_PASSWORD`, roadmap W3 / Codex F14): the TIP composes
/// nothing there and learns nothing. A field with no input-scope object is
/// not a password; one whose scope object refuses to be read is (fail
/// closed). DOGFOOD: browser, Office and Win32 password controls.
pub fn is_password_field(context: &ITfContext, ec: EditCookie) -> bool {
    // SAFETY: property + range reads under the session's cookie; the
    // VARIANT is cleared and the scope array freed on every path.
    unsafe {
        let Ok(property) = context.GetProperty(&GUID_PROP_INPUTSCOPE) else {
            return false;
        };
        let Some(range) = caret_range(context, ec) else {
            return false;
        };
        let Ok(mut value) = property.GetValue(ec, &range) else {
            return false;
        };
        // No input-scope object on this field is the common case (not a
        // password). One that IS there but cannot be read is treated as a
        // password: the fail-CLOSED side, since composing into a secret
        // costs more than composing nothing.
        let has_scope_object = value.Anonymous.Anonymous.vt == VT_UNKNOWN;
        let scope: Option<ITfInputScope> = if has_scope_object {
            (*value.Anonymous.Anonymous.Anonymous.punkVal)
                .as_ref()
                .and_then(|unknown: &IUnknown| unknown.cast().ok())
        } else {
            None
        };
        VariantClear(&mut value).ok();
        let Some(scope) = scope else {
            return has_scope_object;
        };
        let mut scopes = std::ptr::null_mut();
        let mut count = 0u32;
        if scope.GetInputScopes(&mut scopes, &mut count).is_err() || scopes.is_null() {
            return true;
        }
        let is_password = std::slice::from_raw_parts(scopes, count as usize).contains(&IS_PASSWORD);
        CoTaskMemFree(Some(scopes as *const _));
        is_password
    }
}

/// One edit session's view of one context: the composition it holds (moved
/// in from the context's state before the session, moved back after — the
/// state is never borrowed across these calls), the display-attribute atom
/// and the sink a new composition is started with.
pub struct CompositionEditor<'a> {
    context: &'a ITfContext,
    ec: EditCookie,
    sink: &'a ITfCompositionSink,
    display_attribute_atom: u32,
    pub composition: Option<ITfComposition>,
    /// The first TSF error the session hit — the executor's trait has no
    /// error channel, so it is read back after the effects ran.
    pub failure: Option<windows::core::Error>,
    /// Set by `arm_swap`: the caret's range when this IME wrote an auto space.
    /// Its existence is the verdict — a display mode changed afterwards does
    /// not rewrite what is already in the document.
    pub armed: Option<ITfRange>,
    /// Whether this editor mutated document text outside/ending a composition
    /// (`end_with`, non-empty `insert_at_caret`, or `swap_preceding_space`).
    /// Preedit updates alone leave this `false` so a promoted composition arm
    /// stays valid across the buffer's edits.
    pub has_written: bool,
}

impl<'a> CompositionEditor<'a> {
    pub fn new(
        context: &'a ITfContext,
        ec: EditCookie,
        sink: &'a ITfCompositionSink,
        display_attribute_atom: u32,
        composition: Option<ITfComposition>,
    ) -> Self {
        Self {
            context,
            ec,
            sink,
            display_attribute_atom,
            composition,
            failure: None,
            armed: None,
            has_written: false,
        }
    }

    /// Where the composition's caret is on screen (pixels), for the window.
    pub fn caret(&self) -> crate::ui::caret::Caret {
        crate::ui::caret::caret(self.context, self.ec, self.composition.as_ref())
    }

    /// The document this session's context belongs to (the UI-less list
    /// reports it to the host).
    pub fn document(&self) -> Option<windows::Win32::UI::TextServices::ITfDocumentMgr> {
        // SAFETY: a query on the live context.
        unsafe { self.context.GetDocumentMgr() }.ok()
    }

    fn record(&mut self, outcome: Result<()>) {
        if let Err(error) = outcome {
            log::error!("composition.edit_failed error={error}");
            self.failure.get_or_insert(error);
        }
    }

    /// The composition, started at the caret if there is none yet
    /// (`InsertTextAtSelection(QUERYONLY)` → `StartComposition`, khiin
    /// `composition_mgr.rs:new_composition`).
    unsafe fn composition_or_start(&mut self) -> Result<ITfComposition> {
        if let Some(composition) = &self.composition {
            return Ok(composition.clone());
        }
        let insert_at: ITfInsertAtSelection = self.context.cast()?;
        let range = insert_at.InsertTextAtSelection(self.ec, TF_IAS_QUERYONLY, &[])?;
        let context_composition: ITfContextComposition = self.context.cast()?;
        let composition = context_composition.StartComposition(self.ec, &range, self.sink)?;
        self.composition = Some(composition.clone());
        Ok(composition)
    }

    unsafe fn set_preedit(&mut self, text: &str, caret_utf16: u32) -> Result<()> {
        let composition = self.composition_or_start()?;
        let range = composition.GetRange()?;
        let wide = to_wide(text);
        range.SetText(self.ec, 0, &wide)?;
        if self.display_attribute_atom != 0 {
            if let Ok(property) = self.context.GetProperty(&GUID_PROP_ATTRIBUTE) {
                // Clear then set: the clear is what makes TSF notify the
                // host of a change (rakukan `on_compose.rs:379-396`). Both
                // are NON-FATAL styling: a failure loses the underline and
                // nothing else, so it is logged and the text still lands.
                if let Err(error) = property.Clear(self.ec, &range) {
                    log::debug!("composition.attribute_clear_failed error={error}");
                }
                let mut variant = VARIANT::default();
                {
                    // A VT_I4 payload: the discriminant and the matching
                    // union member, written through the ManuallyDrop explicitly.
                    let inner = &mut *variant.Anonymous.Anonymous;
                    inner.vt = VT_I4;
                    inner.Anonymous.lVal = self.display_attribute_atom as i32;
                }
                if let Err(error) = property.SetValue(self.ec, &range, &variant) {
                    log::debug!("composition.attribute_set_failed error={error}");
                }
            }
        }
        // Most keystrokes leave the caret at the end: that is three COM calls
        // (`select_end_of`), not the five a shift is.
        if caret_utf16 as usize == wide.len() {
            return select_end_of(self.context, self.ec, &range);
        }
        select_caret(self.context, self.ec, &range, caret_utf16, wide.len())
    }

    /// Ends the composition with `text` in its place: one `SetText`, the
    /// caret after it, then `EndComposition` (rakukan `end_composition`).
    unsafe fn end_with(&mut self, text: &str) -> Result<()> {
        let Some(composition) = self.composition.clone() else {
            return self.insert_at_caret(text);
        };
        let range = composition.GetRange()?;
        range.SetText(self.ec, 0, &to_wide(text))?;
        self.has_written = true;
        select_end_of(self.context, self.ec, &range)?;
        composition.EndComposition(self.ec)?;
        // The handle is dropped only once the composition really ended: a
        // failure above leaves a live composition the next session must
        // still be able to reach.
        self.composition = None;
        Ok(())
    }

    /// After a failed document write: the composition is ended with
    /// whatever it holds, best effort, so the engine (reset by the caller)
    /// and the document agree that there is no composition. Errors are
    /// logged, not returned — there is nothing left to do about them.
    pub fn abandon(&mut self) {
        // SAFETY: the session's cookie is live for this editor's lifetime.
        unsafe {
            if let Some(composition) = self.composition.take() {
                if let Err(error) = composition.EndComposition(self.ec) {
                    log::error!("composition.abandon_failed error={error}");
                }
            }
        }
    }

    /// Remembers where the caret sits now that an auto space is in front
    /// of it — the position the swap and composition swallow re-check. A host
    /// that cannot answer never arms (the swap degrades to pass-through, as on the Mac).
    pub fn arm_swap(&mut self) {
        // SAFETY: a selection read and gravity update under the live cookie.
        if let Some(caret) = unsafe { caret_range(self.context, self.ec) } {
            // Backward gravity keeps this collapsed range pinned at the boundary
            // immediately before any subsequent composition opened at the caret.
            let _ = unsafe { caret.SetGravity(self.ec, TF_GRAVITY_BACKWARD, TF_GRAVITY_BACKWARD) };
            self.armed = Some(caret);
        }
    }

    /// Text written with no composition open (the auto space, a full-width
    /// glyph outside a composition): at the caret, caret moved after it.
    unsafe fn insert_at_caret(&mut self, text: &str) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        let insert_at: ITfInsertAtSelection = self.context.cast()?;
        let range = insert_at.InsertTextAtSelection(
            self.ec,
            INSERT_TEXT_AT_SELECTION_FLAGS(0),
            &to_wide(text),
        )?;
        self.has_written = true;
        select_end_of(self.context, self.ec, &range)
    }

    /// Writes `text` outside the composition (public face of `insert_at_caret`).
    pub fn insert_external(&mut self, text: &str) {
        // SAFETY: the session's cookie is live for this editor's lifetime.
        let outcome = unsafe { self.insert_at_caret(text) };
        self.record(outcome);
    }

    /// Probes the single character immediately before `anchor` (collapsed to
    /// `collapse_anchor`) and returns that 1-character `ITfRange` only when it
    /// is an ASCII space `' '` or own-armed NBSP (`U+00A0`).
    unsafe fn preceding_space_at(
        &self,
        anchor: &ITfRange,
        collapse_anchor: TfAnchor,
    ) -> Option<ITfRange> {
        let probe = anchor.Clone().ok()?;
        probe.Collapse(self.ec, collapse_anchor).ok()?;
        let mut shifted = 0i32;
        if probe
            .ShiftStart(self.ec, -1, &mut shifted, std::ptr::null())
            .is_err()
            || shifted != -1
        {
            return None;
        }
        let mut text = [0u16; 2];
        let mut length = 0u32;
        if com_out_buffer::range_text(&probe, self.ec, 0, &mut text, &mut length).is_err()
            || length != 1
            || !is_armed_space_utf16(text[0])
        {
            return None;
        }
        Some(probe)
    }

    /// Returns the 1-char range immediately before the caret when the caret is
    /// still a collapsed selection right where `armed_caret` left it and that
    /// preceding character is `' '` or own-armed `U+00A0` (NBSP).
    unsafe fn preceding_auto_space_range(&self, armed_caret: &ITfRange) -> Option<ITfRange> {
        let caret = com_out_buffer::default_selection_range(self.context, self.ec)?;
        if !caret
            .IsEmpty(self.ec)
            .ok()
            .is_some_and(|empty| empty.as_bool())
        {
            return None;
        }
        if armed_caret
            .IsEqualEnd(self.ec, &caret, TF_ANCHOR_END)
            .map(|equal| !equal.as_bool())
            .unwrap_or(true)
        {
            return None;
        }
        self.preceding_space_at(&caret, TF_ANCHOR_END)
    }

    /// Returns the 1-char `' '` or own-armed `U+00A0` (NBSP) range immediately
    /// before the active composition when `armed_caret` is still empty and aligned
    /// with the composition's start anchor (`TF_ANCHOR_START`). Falls back to
    /// `preceding_auto_space_range` if no TSF composition handle is active.
    unsafe fn preceding_auto_space_before_composition(
        &self,
        armed_caret: &ITfRange,
    ) -> Option<ITfRange> {
        let Some(composition) = &self.composition else {
            return self.preceding_auto_space_range(armed_caret);
        };
        let comp_range = composition.GetRange().ok()?;
        if !armed_caret
            .IsEmpty(self.ec)
            .ok()
            .is_some_and(|empty| empty.as_bool())
        {
            return None;
        }
        if !armed_caret
            .IsEqualStart(self.ec, &comp_range, TF_ANCHOR_START)
            .ok()
            .is_some_and(|equal| equal.as_bool())
        {
            return None;
        }
        self.preceding_space_at(&comp_range, TF_ANCHOR_START)
    }

    /// Verifies that the armed auto-inserted space is still immediately before a
    /// collapsed caret at `armed_caret`, without mutating the document.
    #[allow(dead_code)]
    pub fn has_preceding_auto_space(&self, armed_caret: &ITfRange) -> bool {
        // SAFETY: range arithmetic under the live cookie.
        unsafe { self.preceding_auto_space_range(armed_caret).is_some() }
    }

    /// Reads the 1-character host cursor snapshot around the active caret (or
    /// marked composition range when `is_composing`), distinguishing BOF/EOF
    /// (`shifted == 0` → `""`, still `HostContextAvailable`) from COM failure
    /// (`HostContextUnavailable`) and decoding UTF-16 surrogate pairs.
    pub fn host_cursor_context(
        &self,
        armed_caret: Option<&ITfRange>,
        is_composing: bool,
    ) -> HostCursorContext {
        let unavailable = HostCursorContext {
            availability: HostContextAvailability::HostContextUnavailable as i32,
            ..HostCursorContext::default()
        };
        // SAFETY: range arithmetic runs under the session's live cookie; cloned
        // `ITfRange` instances are owned locally and dropped before returning.
        unsafe {
            let (anchor, caret_matches_arm) = if is_composing {
                let Some(composition) = &self.composition else {
                    return unavailable;
                };
                let Ok(comp_range) = composition.GetRange() else {
                    return unavailable;
                };
                let matched = armed_caret.is_some_and(|armed| {
                    armed
                        .IsEmpty(self.ec)
                        .ok()
                        .is_some_and(|empty| empty.as_bool())
                        && armed
                            .IsEqualStart(self.ec, &comp_range, TF_ANCHOR_START)
                            .ok()
                            .is_some_and(|equal| equal.as_bool())
                });
                (comp_range, matched)
            } else {
                let Some(caret) = com_out_buffer::default_selection_range(self.context, self.ec)
                else {
                    return unavailable;
                };
                match caret.IsEmpty(self.ec) {
                    Ok(empty) if empty.as_bool() => {}
                    Ok(_) => {
                        return HostCursorContext {
                            availability: HostContextAvailability::HostContextSelection as i32,
                            ..HostCursorContext::default()
                        };
                    }
                    Err(_) => return unavailable,
                }
                let matched = armed_caret.is_some_and(|armed| {
                    armed
                        .IsEqualEnd(self.ec, &caret, TF_ANCHOR_END)
                        .ok()
                        .is_some_and(|equal| equal.as_bool())
                });
                (caret, matched)
            };

            let Some((char_before, can_delete_surrounding)) = self.read_char_before(&anchor) else {
                return HostCursorContext {
                    caret_matches_arm,
                    ..unavailable
                };
            };
            // Best-effort 1-char look-ahead: EOF (`shifted == 0`) or error yields `""`.
            let char_after = self.read_char_after(&anchor).unwrap_or_default();

            let char_before = normalize_armed_char_before(char_before, caret_matches_arm);
            HostCursorContext {
                availability: HostContextAvailability::HostContextAvailable as i32,
                caret_matches_arm,
                char_before,
                char_after,
                can_delete_surrounding,
            }
        }
    }

    unsafe fn read_char_before(&self, anchor: &ITfRange) -> Option<(String, bool)> {
        let mut cursor = anchor.Clone().ok()?;
        cursor.Collapse(self.ec, TF_ANCHOR_START).ok()?;
        let mut scalars: Vec<String> = Vec::new();
        for _ in 0..8 {
            let probe = cursor.Clone().ok()?;
            let mut shifted = 0i32;
            if probe
                .ShiftStart(self.ec, -1, &mut shifted, std::ptr::null())
                .is_err()
            {
                if scalars.is_empty() {
                    return None;
                }
                break;
            }
            if shifted == 0 {
                if scalars.is_empty() {
                    return Some((String::new(), false));
                }
                break;
            }
            if shifted != -1 {
                if scalars.is_empty() {
                    return None;
                }
                break;
            }
            let mut text = [0u16; 2];
            let mut length = 0u32;
            if com_out_buffer::range_text(&probe, self.ec, 0, &mut text, &mut length).is_err()
                || length == 0
            {
                if scalars.is_empty() {
                    return None;
                }
                break;
            }
            let decoded = if length == 1 && (0xDC00..=0xDFFF).contains(&text[0]) {
                let mut shifted_pair = 0i32;
                if probe
                    .ShiftStart(self.ec, -1, &mut shifted_pair, std::ptr::null())
                    .is_err()
                    || shifted_pair != -1
                {
                    if scalars.is_empty() {
                        return None;
                    }
                    break;
                }
                let mut pair = [0u16; 2];
                let mut pair_len = 0u32;
                if com_out_buffer::range_text(&probe, self.ec, 0, &mut pair, &mut pair_len).is_err()
                    || pair_len == 0
                {
                    if scalars.is_empty() {
                        return None;
                    }
                    break;
                }
                String::from_utf16_lossy(&pair[..pair_len as usize])
            } else {
                String::from_utf16_lossy(&text[..length as usize])
            };
            let is_mark = decoded.chars().next().is_some_and(is_combining_mark);
            scalars.push(decoded);
            if !is_mark {
                break;
            }
            cursor = probe;
            if cursor.Collapse(self.ec, TF_ANCHOR_START).is_err() {
                break;
            }
        }
        scalars.reverse();
        Some((scalars.concat(), true))
    }

    unsafe fn read_char_after(&self, anchor: &ITfRange) -> Option<String> {
        let probe = anchor.Clone().ok()?;
        probe.Collapse(self.ec, TF_ANCHOR_END).ok()?;
        let mut shifted = 0i32;
        probe
            .ShiftEnd(self.ec, 1, &mut shifted, std::ptr::null())
            .ok()?;
        if shifted != 1 {
            return Some(String::new());
        }
        let mut text = [0u16; 2];
        let mut length = 0u32;
        com_out_buffer::range_text(&probe, self.ec, 0, &mut text, &mut length).ok()?;
        if length == 0 {
            return Some(String::new());
        }
        let decoded = if length == 1 && (0xD800..=0xDBFF).contains(&text[0]) {
            let mut shifted_pair = 0i32;
            if probe
                .ShiftEnd(self.ec, 1, &mut shifted_pair, std::ptr::null())
                .is_err()
                || shifted_pair != 1
            {
                return Some(String::new());
            }
            let mut pair = [0u16; 2];
            let mut pair_len = 0u32;
            if com_out_buffer::range_text(&probe, self.ec, 0, &mut pair, &mut pair_len).is_err()
                || pair_len == 0
            {
                return Some(String::new());
            }
            String::from_utf16_lossy(&pair[..pair_len as usize])
        } else {
            String::from_utf16_lossy(&text[..length as usize])
        };
        Some(decoded)
    }

    /// The auto-space swap (`guá ` + `?` → `guá? `, §23): only when the
    /// caret is still exactly where the space left it (`armed_caret`, an
    /// `ITfRange` that tracks the document), is a collapsed selection, and
    /// the character before it is a space — the Mac's three verifications
    /// against the document, never assumed. Answers whether the rewrite
    /// happened.
    pub fn swap_preceding_space(&mut self, replacement: &str, armed_caret: &ITfRange) -> bool {
        // SAFETY: range arithmetic under the live cookie; `probe` is a
        // fresh clone owned by this function.
        unsafe {
            let Some(probe) = self.preceding_auto_space_range(armed_caret) else {
                return false;
            };
            if probe.SetText(self.ec, 0, &to_wide(replacement)).is_err() {
                return false;
            }
            self.has_written = true;
            select_end_of(self.context, self.ec, &probe).is_ok()
        }
    }

    /// Commits `text` replacing the active composition, swallowing the
    /// preceding armed `' '` or own-armed `U+00A0` (NBSP) immediately before
    /// the composition start when `armed_caret` still sits there
    /// (leading-hyphen commits and Han-Lo OFF romanization→Hanji commits).
    pub fn commit_swallowing_preceding_space(&mut self, text: &str, armed_caret: &ITfRange) {
        // SAFETY: range and composition edits run under the session's live
        // cookie; `space_probe` starts 1 char before the active composition's
        // start anchor (never past its end anchor) or immediately before the
        // collapsed caret when no composition is active.
        unsafe {
            if let Some(space_probe) = self.preceding_auto_space_before_composition(armed_caret) {
                if let Some(composition) = &self.composition {
                    // Expand the active composition backward to cover the
                    // preceding armed `' '` or own-armed `U+00A0` so
                    // `end_with(text)` replaces both the space and the preedit
                    // in one `SetText` inside the composition. Calling
                    // `space_probe.SetText` outside an active composition fails
                    // with `TF_E_RANGE_NOT_COVERED` (0x80040507).
                    if let Err(error) = composition.ShiftStart(self.ec, &space_probe) {
                        log::debug!("composition.shift_start_failed error={error}");
                    }
                } else {
                    let outcome = space_probe
                        .SetText(self.ec, 0, &to_wide(text))
                        .and_then(|()| {
                            self.has_written = true;
                            select_end_of(self.context, self.ec, &space_probe)
                        });
                    self.record(outcome);
                    return;
                }
            }
            let outcome = self.end_with(text);
            self.record(outcome);
        }
    }
}

impl ComposingEffectExecutor for CompositionEditor<'_> {
    fn execute(&mut self, effect: &Effect) {
        // SAFETY: every call runs under the session's cookie on the live
        // context; the composition handle is this editor's own.
        let outcome = unsafe {
            match effect {
                Effect::UpdatePreedit { text, caret_utf16 } => self.set_preedit(text, *caret_utf16),
                Effect::ClearPreeditWithoutCommit => self.end_with(""),
                Effect::CommitTextReplacingPreedit(text) => self.end_with(text),
                // No autocomplete surface, no prediction UI (the engine applied the
                // next-word handshake already).
                Effect::ClearCandidates
                | Effect::RefreshCandidates
                | Effect::ResetCandidateContext
                | Effect::NextWordDecided => Ok(()),
            }
        };
        self.record(outcome);
    }
}

/// An executor that writes nothing: for a composition the HOST already
/// ended (`OnCompositionTerminated`) — the text stays as the host left it
/// and only the engine is reset.
pub struct NullExecutor;

impl ComposingEffectExecutor for NullExecutor {
    fn execute(&mut self, _effect: &Effect) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_armed_space_utf16_accepts_ascii_space_and_nbsp_only() {
        assert!(is_armed_space_utf16(u16::from(b' ')));
        assert!(is_armed_space_utf16(0x00A0));
        assert!(!is_armed_space_utf16(0x3000));
        assert!(!is_armed_space_utf16(u16::from(b'\t')));
        assert!(!is_armed_space_utf16(u16::from(b'a')));
    }

    #[test]
    fn normalize_armed_char_before_promotes_nbsp_only_when_caret_matches_arm() {
        assert_eq!(
            normalize_armed_char_before("\u{00A0}".to_owned(), true),
            " "
        );
        assert_eq!(
            normalize_armed_char_before("\u{00A0}".to_owned(), false),
            "\u{00A0}"
        );
        assert_eq!(normalize_armed_char_before(" ".to_owned(), false), " ");
        assert_eq!(
            normalize_armed_char_before("\u{3000}".to_owned(), true),
            "\u{3000}"
        );
        assert_eq!(normalize_armed_char_before("á".to_owned(), true), "á");
    }
}
