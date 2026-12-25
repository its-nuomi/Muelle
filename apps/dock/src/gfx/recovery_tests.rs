//! Text placement, and drawing errors that reach the observer.

use super::{
    text::{input_badge_label, optical_center_origin, text_reads_rtl},
    *,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use windows::Win32::{
    Foundation::D2DERR_RECREATE_TARGET,
    System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    },
};

#[test]
fn input_badge_label_uses_ime_glyph_directly_when_present() {
    assert_eq!(input_badge_label("EN"), "EN");
    assert_eq!(input_badge_label("FIL"), "FIL");
    assert_eq!(input_badge_label("ZH:中"), "中");
    assert_eq!(input_badge_label("ZH:A"), "A");
    assert_eq!(input_badge_label("JA:あ"), "あ");
    assert_eq!(input_badge_label("JA:カ"), "カ");
    assert_eq!(input_badge_label("KO:한"), "한");
    assert_eq!(input_badge_label("ZH:"), "ZH");
    assert_eq!(input_badge_label(""), "");
    assert_eq!(input_badge_label(":"), "");
    assert_eq!(input_badge_label(":A"), "A");
    assert_eq!(input_badge_label("JA:あ:extra"), "あ:extra");
}

#[test]
fn input_labels_use_the_same_slot_across_ime_modes_and_dpi() -> Result<()> {
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    for scale in [0.7, 1.0, 1.25, 1.5, 2.0, 2.5] {
        for ink in [Ink::Dark, Ink::Light] {
            let english = gfx.input_brush("EN", scale, ink)?;
            assert_eq!(english.width, (24.0 * scale).round());
            assert_eq!(english.height, (16.0 * scale).round());
            for label in [
                "FR",
                "DE",
                "RU",
                "AR",
                "FIL",
                "ZH:A",
                "ZH:中",
                "JA:あ",
                "JA:カ",
                "JA:ｶ",
                "JA:Ａ",
                "KO:한",
                "",
                ":",
                ":A",
                "JA:あ:extra",
                "🌐",
            ] {
                let brush = gfx.input_brush(label, scale, ink)?;
                assert_eq!(
                    (brush.width, brush.height),
                    (english.width, english.height),
                    "{label} at {scale}x"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn optical_center_origin_aligns_ink_bounds_to_canvas_center() {
    // Uppercase Latin glyph sitting lower inside its line box:
    // ink occupies x=[10, 20], y=[8, 19] inside a 30x24 layout on a 36x24 badge.
    let origin = optical_center_origin(
        36.0,
        24.0,
        30.0,
        24.0,
        3.0,
        DWRITE_OVERHANG_METRICS {
            left: -10.0,
            top: -8.0,
            right: -10.0,
            bottom: -5.0,
        },
    );
    assert_eq!(origin.X, 3.0);
    assert_eq!(origin.Y, -1.5);

    // Already-centered CJK glyph: ink occupies y=[5, 19] inside 30x24.
    let cjk = optical_center_origin(
        36.0,
        24.0,
        30.0,
        24.0,
        3.0,
        DWRITE_OVERHANG_METRICS {
            left: -8.0,
            top: -5.0,
            right: -8.0,
            bottom: -5.0,
        },
    );
    assert_eq!(cjk.X, 3.0);
    assert_eq!(cjk.Y, 0.0);

    // Zero, inverted, and NaN overhang metrics fall back cleanly.
    for degenerate in [
        DWRITE_OVERHANG_METRICS::default(),
        DWRITE_OVERHANG_METRICS {
            left: -20.0,
            top: -15.0,
            right: -20.0,
            bottom: -15.0,
        },
        DWRITE_OVERHANG_METRICS {
            left: f32::NAN,
            top: f32::NAN,
            right: f32::NAN,
            bottom: f32::NAN,
        },
    ] {
        let fallback = optical_center_origin(36.0, 24.0, 30.0, 24.0, 3.0, degenerate);
        assert_eq!(fallback.X, 3.0);
        assert_eq!(fallback.Y, 0.0);
    }
}

#[test]
fn directwrite_overhang_lifts_latin_caps_more_than_cjk() -> Result<()> {
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let scale = 1.5f32;
    let measure = |label: &str| -> Result<(Vector2, DWRITE_OVERHANG_METRICS)> {
        let font_size = 10.5 * scale;
        let utf16: Vec<u16> = label.encode_utf16().collect();
        let width = (24.0 * scale).round();
        let height = (16.0 * scale).round();
        let padding = (2.0 * scale).round();
        let layout_width = width - 2.0 * padding;
        unsafe {
            let format = gfx.dwrite.CreateTextFormat(
                text_font(),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font_size,
                w!(""),
            )?;
            format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let layout = gfx
                .dwrite
                .CreateTextLayout(&utf16, &format, layout_width, height)?;
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let overhang = layout.GetOverhangMetrics()?;
            let origin =
                optical_center_origin(width, height, layout_width, height, padding, overhang);
            Ok((origin, overhang))
        }
    };
    let (a_origin, a_overhang) = measure("A")?;
    let (en_origin, en_overhang) = measure("EN")?;
    let (zh_origin, zh_overhang) = measure("中")?;
    assert!(
        a_origin.Y < -0.5,
        "expected 'A' to shift upward, got {a_origin:?} ({a_overhang:?})"
    );
    assert!(
        en_origin.Y < -0.5,
        "expected 'EN' to shift upward, got {en_origin:?} ({en_overhang:?})"
    );
    assert!(
        zh_origin.Y.abs() < 1.5,
        "expected '中' to stay near vertical center, got {zh_origin:?} ({zh_overhang:?})"
    );
    Ok(())
}

#[test]
fn labels_follow_the_first_letter_instead_of_the_ui_locale() {
    for text in [
        "العربية",
        "(فارغ)",
        "65% مستخدم",
        "\u{2067}جارٍ التحديث…\u{2069}",
    ] {
        assert!(text_reads_rtl(text), "{text}");
    }
    for text in [
        "Muelle",
        "Claude Code (العربية)",
        "繁體中文",
        "हिन्दी",
        "বাংলা",
        "65%",
        "",
    ] {
        assert!(!text_reads_rtl(text), "{text}");
    }
}

#[test]
fn drawing_error_reaches_observer_and_balances_begin_end_draw() -> Result<()> {
    static ERRORS: AtomicUsize = AtomicUsize::new(0);
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?.with_error_handler(|_| {
        ERRORS.fetch_add(1, Ordering::Relaxed);
    });
    gfx.check_device()?;
    // Synthetic loss at the drawing boundary; the real software device
    // remains usable, allowing us to verify EndDraw ran despite the error.
    let failed = gfx.draw_surface(2, 2, |_| {
        Err(windows::core::Error::from_hresult(D2DERR_RECREATE_TARGET).into())
    });
    assert!(failed.is_err());
    assert_eq!(ERRORS.load(Ordering::Relaxed), 1);
    gfx.draw_surface(2, 2, |_| Ok(()))?;
    gfx.check_device()?;
    Ok(())
}
