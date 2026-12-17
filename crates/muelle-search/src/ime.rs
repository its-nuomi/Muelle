//! Text an input method is still composing (Vietnamese Telex, Japanese,
//! Chinese, Korean). Windows would show it in a floating window of its own and
//! hand over only the finished text; the search box shows it where it is being
//! typed instead, so the results follow every keystroke.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::Ime::{
    CANDIDATEFORM, CFS_CANDIDATEPOS, CPS_CANCEL, GCS_COMPSTR, GCS_RESULTSTR,
    IME_COMPOSITION_STRING, ImmGetCompositionStringW, ImmGetContext, ImmNotifyIME,
    ImmReleaseContext, ImmSetCandidateWindow, NI_COMPOSITIONSTR,
};

use crate::textfield::TextField;

/// What a `WM_IME_COMPOSITION` carries: text the input method has finished,
/// and the text it is still composing (empty once composing ends).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Composition {
    pub result: Option<String>,
    pub composing: Option<String>,
}

/// Reads the strings a `WM_IME_COMPOSITION` with these `flags` announces.
pub fn read(window: HWND, flags: u32) -> Composition {
    // SAFETY: The input context of our own window, released below.
    let context = unsafe { ImmGetContext(window) };
    if context.is_invalid() {
        return Composition::default();
    }
    let get = |kind: IME_COMPOSITION_STRING| {
        (flags & kind.0 != 0).then(|| {
            // SAFETY: Asking for the size first, then filling that many bytes.
            unsafe {
                let bytes = ImmGetCompositionStringW(context, kind, None, 0);
                let mut units = vec![0u16; usize::try_from(bytes).unwrap_or(0) / 2];
                if !units.is_empty() {
                    ImmGetCompositionStringW(
                        context,
                        kind,
                        Some(units.as_mut_ptr().cast()),
                        (units.len() * 2) as u32,
                    );
                }
                String::from_utf16_lossy(&units)
            }
        })
    };
    let composition = Composition {
        result: get(GCS_RESULTSTR),
        composing: get(GCS_COMPSTR),
    };
    // SAFETY: Releasing the context taken above.
    unsafe {
        let _ = ImmReleaseContext(window, context);
    }
    composition
}

/// Puts the candidate list (Japanese, Chinese) just below the search bar,
/// at `left` and `bottom` in window pixels.
pub fn place_candidates(window: HWND, left: i32, bottom: i32) {
    // SAFETY: The input context of our own window, released below.
    unsafe {
        let context = ImmGetContext(window);
        if context.is_invalid() {
            return;
        }
        let form = CANDIDATEFORM {
            dwIndex: 0,
            dwStyle: CFS_CANDIDATEPOS,
            ptCurrentPos: POINT { x: left, y: bottom },
            rcArea: RECT::default(),
        };
        let _ = ImmSetCandidateWindow(context, &form);
        let _ = ImmReleaseContext(window, context);
    }
}

/// Drops whatever is being composed, as when the window hides.
pub fn cancel(window: HWND) {
    // SAFETY: The input context of our own window, released below.
    unsafe {
        let context = ImmGetContext(window);
        if context.is_invalid() {
            return;
        }
        let _ = ImmNotifyIME(context, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
        let _ = ImmReleaseContext(window, context);
    }
}

/// Puts `composition` into `field` in place of the `composed` characters
/// before the caret that were being composed until now. Returns how many
/// characters are being composed after it.
pub fn apply(field: &mut TextField, composed: usize, composition: Composition) -> usize {
    for _ in 0..composed {
        field.backspace(false);
    }
    if let Some(result) = composition.result {
        field.insert(&result);
    }
    match composition.composing {
        Some(text) if !text.is_empty() => {
            let before = field.len();
            field.insert(&text);
            // Fewer when the field is full.
            field.len().saturating_sub(before)
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compose(field: &mut TextField, composed: usize, result: &str, composing: &str) -> usize {
        let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        apply(
            field,
            composed,
            Composition {
                result: some(result),
                composing: Some(composing.to_owned()),
            },
        )
    }

    #[test]
    fn telex_shows_each_step_then_keeps_the_word() {
        let mut field = TextField::default();
        field.insert("xin ");
        // v, vi, vie, viê (ee), việ (j), việt: each replaces the last.
        let mut composed = 0;
        for step in ["v", "vi", "vie", "viê", "việ", "việt"] {
            composed = compose(&mut field, composed, "", step);
            assert_eq!(field.text(), format!("xin {step}"));
        }
        // A space ends the word: it is kept, and nothing is composing.
        composed = compose(&mut field, composed, "việt ", "");
        assert_eq!(composed, 0);
        assert_eq!(field.text(), "xin việt ");
    }

    #[test]
    fn cancelling_removes_what_was_composing() {
        let mut field = TextField::default();
        let composed = compose(&mut field, 0, "", "nihon");
        assert_eq!(compose(&mut field, composed, "", ""), 0);
        assert!(field.is_empty());
    }

    #[test]
    fn composing_replaces_a_selection() {
        let mut field = TextField::default();
        field.insert("old");
        field.select_all();
        compose(&mut field, 0, "", "đ");
        assert_eq!(field.text(), "đ");
    }
}
