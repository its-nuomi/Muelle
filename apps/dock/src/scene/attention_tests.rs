//! Badges, indicators, progress bars and the shimmer, on real visuals.

use super::{badges::progress_rect, *};
use muelle_core::{
    layout::{Metrics, layout},
    magnify::{Magnifier, magnify},
};

#[test]
fn attention_stays_inside_small_magnified_and_high_dpi_icons() {
    for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
        for width in [16.0, 32.0, 48.0, 96.0] {
            let icon = Rect {
                x: 17.0,
                y: -32.0,
                width: width * scale,
                height: width * scale,
            };
            let overlay = overlay_rect(icon);
            assert!(overlay.width > 0.0 && overlay.x + overlay.width > icon.x + icon.width * 0.8);
            assert!(overlay.y <= icon.y && overlay.y + overlay.height > icon.y);
            let badge = attention_rect(icon, scale);
            assert!(badge.x >= icon.x && badge.y >= icon.y);
            assert!(badge.x + badge.width <= icon.x + icon.width);
            assert!(badge.y + badge.height <= icon.y + icon.height);
            assert!(badge.width > 0.0);
        }
    }
}

#[test]
#[ignore = "Requires Windows desktop composition"]
fn shimmer_state_follows_the_saved_setting() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let scale = 1.25;
    let layout = layout(
        &[ItemKind::Icon, ItemKind::Icon],
        &Metrics::DEFAULT.scaled(scale),
    );
    let contents = [SlotContent::default(); 2];
    let active = Scene::build(
        &gfx,
        &SceneInput {
            layout: &layout,
            contents: &contents,
            theme: Theme::new(Look {
                material: crate::appearance::Material::Standard,
                light: true,
                glass: Glass::Blurred,
            }),
            scale,
            frame: DockFrame::new(DockEdge::Bottom, (0.0, 0.0), layout.height),
            shimmer_enabled: true,
            remove_label: None,
        },
    )?;
    let shimmer = active
        .shimmer
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("scene did not create shimmer"))?;
    assert!(shimmer.enabled.get());
    active.set_shimmer_visible(true)?;
    assert!(shimmer.running.get());
    active.set_shimmer_enabled(false);
    active.set_shimmer_visible(true)?;
    assert!(!shimmer.enabled.get());
    assert!(!shimmer.running.get());

    let inactive = Scene::build(
        &gfx,
        &SceneInput {
            layout: &layout,
            contents: &contents,
            theme: Theme::new(Look {
                material: crate::appearance::Material::Standard,
                light: true,
                glass: Glass::Blurred,
            }),
            scale,
            frame: DockFrame::new(DockEdge::Bottom, (0.0, 0.0), layout.height),
            shimmer_enabled: false,
            remove_label: None,
        },
    )?;
    assert!(
        !inactive
            .shimmer
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("scene did not create shimmer"))?
            .enabled
            .get()
    );
    Ok(())
}

#[test]
#[ignore = "Requires Windows desktop composition"]
fn windows_app_badges_show_counts_and_dots_at_the_icons_corner() -> Result<()> {
    use muelle_shell::app_badges::Badge;
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let scale = 1.25;
    let layout = layout(
        &[ItemKind::Icon, ItemKind::Icon],
        &Metrics::DEFAULT.scaled(scale),
    );
    let contents = [SlotContent::default(); 2];
    let mut scene = Scene::build(
        &gfx,
        &SceneInput {
            layout: &layout,
            contents: &contents,
            theme: Theme::new(Look {
                material: crate::appearance::Material::Standard,
                light: true,
                glass: Glass::Blurred,
            }),
            scale,
            frame: DockFrame::new(DockEdge::Bottom, (0.0, 0.0), layout.height),
            shimmer_enabled: true,
            remove_label: None,
        },
    )?;
    let visual = |scene: &Scene, index: usize| {
        scene.counts[index]
            .as_ref()
            .map(|(_, visual, aspect)| (visual.clone(), *aspect))
    };
    scene.set_counts(&gfx, [Some(Badge::Count(7)), Some(Badge::Dot)].into_iter())?;
    let (seven, round) = visual(&scene, 0).ok_or_else(|| anyhow::anyhow!("no count"))?;
    let (_, dot) = visual(&scene, 1).ok_or_else(|| anyhow::anyhow!("no dot"))?;
    // One digit and a dot are circles.
    assert!((round - 1.0).abs() < 0.01 && (dot - 1.0).abs() < 0.01);
    // The same badge keeps its visual; another count makes a new one,
    // wider for more digits.
    scene.set_counts(&gfx, [Some(Badge::Count(7)), Some(Badge::Dot)].into_iter())?;
    assert!(visual(&scene, 0).is_some_and(|(kept, _)| kept == seven));
    scene.set_counts(
        &gfx,
        [Some(Badge::Count(128)), Some(Badge::Dot)].into_iter(),
    )?;
    let (many, wide) = visual(&scene, 0).ok_or_else(|| anyhow::anyhow!("no count"))?;
    assert!(many != seven && wide > 1.3);
    let state = magnify(
        &layout,
        24.0 * scale,
        1.0,
        &Magnifier {
            range: 144.0 * scale,
            max_scale: 1.6,
        },
    );
    scene.apply(&Frame {
        state: &state,
        hovered: None,
        lifts: &[0.0, 0.0],
        drag: None,
        target: None,
        slide: 0.0,
        snap: true,
        visible: true,
    })?;
    // At the icon's top right, ending where an overlay would.
    let icon = state.rects[0];
    let corner = overlay_rect(icon);
    let (size, offset) = (many.Size()?, many.Offset()?);
    assert!(size.Y > 0.0 && size.X > size.Y);
    assert!((offset.X + size.X - (corner.x + corner.width)).abs() <= 1.0);
    assert!(offset.Y <= icon.y + 1.0);
    scene.set_counts(&gfx, [None, None].into_iter())?;
    assert!(scene.counts.iter().all(Option::is_none));
    Ok(())
}

#[test]
#[ignore = "Requires Windows desktop composition"]
fn native_app_overlays_keep_their_visual_follow_the_icon_and_go() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let scale = 1.25;
    let layout = layout(
        &[ItemKind::Icon, ItemKind::Icon],
        &Metrics::DEFAULT.scaled(scale),
    );
    let contents = [SlotContent::default(); 2];
    let mut scene = Scene::build(
        &gfx,
        &SceneInput {
            layout: &layout,
            contents: &contents,
            theme: Theme::new(Look {
                material: crate::appearance::Material::Standard,
                light: true,
                glass: Glass::Blurred,
            }),
            scale,
            frame: DockFrame::new(DockEdge::Bottom, (0.0, 0.0), layout.height),
            shimmer_enabled: true,
            remove_label: None,
        },
    )?;
    let root = scene.root.clone();
    // A red dot with an unread count, as Slack sends it.
    let image = Rc::new(IconImage {
        width: 16,
        height: 16,
        bgra: [60u8, 59, 255, 255].repeat(256),
    });
    scene.set_overlays(&gfx, [Some(image.clone()), None].into_iter())?;
    let visual = scene.overlays[0]
        .as_ref()
        .map(|(_, visual)| visual.clone())
        .ok_or_else(|| anyhow::anyhow!("missing overlay"))?;
    assert!(scene.overlays[1].is_none());
    // The same image again keeps its visual.
    scene.set_overlays(&gfx, [Some(image), None].into_iter())?;
    assert!(
        scene.overlays[0]
            .as_ref()
            .is_some_and(|(_, kept)| *kept == visual)
    );
    let state = magnify(
        &layout,
        24.0 * scale,
        1.0,
        &Magnifier {
            range: 144.0 * scale,
            max_scale: 1.6,
        },
    );
    scene.apply(&Frame {
        state: &state,
        hovered: None,
        lifts: &[0.0, 0.0],
        drag: None,
        target: None,
        slide: 0.0,
        snap: true,
        visible: true,
    })?;
    let icon = state.rects[0];
    assert!(visual.Size()?.X > 0.0);
    assert!(visual.Offset()?.X > icon.x);
    scene.set_overlays(&gfx, [None, None].into_iter())?;
    assert!(scene.overlays.iter().all(Option::is_none));
    assert!(scene.root == root);
    Ok(())
}

#[test]
fn progress_bars_sit_inside_the_bottom_of_small_magnified_and_high_dpi_icons() {
    for (side, scale) in [(24.0, 1.0), (48.0, 1.0), (77.0, 1.6), (40.0, 2.5)] {
        let icon = Rect {
            x: 10.0,
            y: 5.0,
            width: side,
            height: side,
        };
        let bar = progress_rect(icon, scale);
        assert!(bar.x >= icon.x && bar.x + bar.width <= icon.x + icon.width);
        assert!(bar.y >= icon.y + icon.height / 2.0, "in the lower half");
        assert!(bar.y + bar.height <= icon.y + icon.height);
        assert!(bar.height >= 2.0 && bar.height <= 8.0 * scale);
        assert!(bar.width > bar.height * 4.0, "reads as a bar");
    }
}

#[test]
fn open_app_indicators_keep_clear_of_icons_and_rim_in_compact_and_shrunk_docks() {
    use muelle_config::DockDensity;

    let densities = [
        DockDensity::Compact,
        DockDensity::Normal,
        DockDensity::Spacious,
    ];
    for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
        let dot_size = indicator_size(scale);
        let gutter = indicator_gutter(scale);
        let stroke = scale.max(1.0);
        for icon_size in [24.0_f32, 32.0, 45.0, 47.0, 48.0, 64.0, 96.0] {
            let mut heights = Vec::new();
            for density in densities {
                let (gap, padding) = density.spacing();
                for shrink in [1.0_f32, 0.72] {
                    let mut metrics = Metrics {
                        icon: icon_size,
                        gap,
                        padding,
                        ..Metrics::DEFAULT
                    }
                    .scaled(scale * shrink);
                    metrics.edge_padding = gutter;
                    let mut dock = layout(&[ItemKind::Icon; 3], &metrics);
                    dock.height = dock.height.round();
                    if shrink == 1.0 {
                        heights.push(dock.height);
                    }

                    let dot_v = indicator_y(dock.height, scale);
                    for edge in [DockEdge::Bottom, DockEdge::Left, DockEdge::Right] {
                        let frame = DockFrame::new(edge, (100.0, 200.0), dock.height);
                        let slot = dock.slots[0].rect;
                        let icon = frame.rect(slot);
                        let dot = frame.rect(Rect {
                            x: slot.x + (slot.width - dot_size) / 2.0,
                            y: dot_v,
                            width: dot_size,
                            height: dot_size,
                        });
                        let plate = frame.rect(Rect {
                            x: 0.0,
                            y: 0.0,
                            width: dock.width.round(),
                            height: dock.height,
                        });

                        let (icon_to_dot, dot_to_outer) = match edge {
                            DockEdge::Bottom => (
                                dot.y.round() - (icon.y.round() + icon.height.round()),
                                (plate.y + plate.height) - (dot.y.round() + dot_size),
                            ),
                            DockEdge::Left => (
                                icon.x.round() - (dot.x.round() + dot_size),
                                dot.x.round() - plate.x,
                            ),
                            DockEdge::Right => (
                                dot.x.round() - (icon.x.round() + icon.width.round()),
                                (plate.x + plate.width) - (dot.x.round() + dot_size),
                            ),
                        };
                        assert!(
                            icon_to_dot >= (2.0 * scale).floor().max(2.0),
                            "dot crowded icon ({icon_to_dot}px) for {density:?} {edge:?} scale={scale} icon={icon_size} shrink={shrink}"
                        );
                        assert!(
                            dot_to_outer >= stroke,
                            "dot overlapped dock rim ({dot_to_outer}px < {stroke}px) for {density:?} {edge:?} scale={scale}"
                        );
                    }
                }
            }
            assert!(
                heights[0] < heights[1] && heights[1] < heights[2],
                "compact should stay shorter than normal and spacious: {heights:?} (scale={scale}, icon={icon_size})"
            );
        }
    }
}

#[test]
#[ignore = "Requires Windows desktop composition"]
fn progress_bars_keep_their_visual_follow_the_icon_and_go() -> Result<()> {
    use muelle_shell::taskband::{Progress, ProgressState};
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    let scale = 1.25;
    let layout = layout(
        &[ItemKind::Icon, ItemKind::Icon],
        &Metrics::DEFAULT.scaled(scale),
    );
    let contents = [SlotContent::default(); 2];
    let mut scene = Scene::build(
        &gfx,
        &SceneInput {
            layout: &layout,
            contents: &contents,
            theme: Theme::new(Look {
                material: crate::appearance::Material::Standard,
                light: true,
                glass: Glass::Blurred,
            }),
            scale,
            frame: DockFrame::new(DockEdge::Bottom, (0.0, 0.0), layout.height),
            shimmer_enabled: true,
            remove_label: None,
        },
    )?;
    let downloading = Progress {
        state: ProgressState::Normal,
        fraction: 0.4,
    };
    scene.set_progress(&gfx, [Some(downloading), None].into_iter())?;
    let visual = scene.progress[0]
        .as_ref()
        .map(|bar| bar.visual.clone())
        .ok_or_else(|| anyhow::anyhow!("missing progress bar"))?;
    assert!(scene.progress[1].is_none());
    assert_eq!(
        scene.progress[0].as_ref().map(|bar| bar
            .fill
            .RelativeSizeAdjustment()
            .map(|size| size.X)
            .ok()),
        Some(Some(0.4))
    );
    // More done, then paused: the same visual, redrawn.
    let paused = Progress {
        state: ProgressState::Paused,
        fraction: 0.7,
    };
    scene.set_progress(&gfx, [Some(paused), None].into_iter())?;
    let bar = scene.progress[0]
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("progress bar dropped"))?;
    assert!(bar.visual == visual);
    assert_eq!(bar.shown, paused);
    assert_eq!(bar.fill.RelativeSizeAdjustment()?.X, 0.7);
    // An indeterminate bar is full.
    let busy = Progress {
        state: ProgressState::Indeterminate,
        fraction: 0.7,
    };
    scene.set_progress(&gfx, [Some(busy), None].into_iter())?;
    assert_eq!(
        scene.progress[0].as_ref().map(|bar| bar
            .fill
            .RelativeSizeAdjustment()
            .map(|size| size.X)
            .ok()),
        Some(Some(1.0))
    );
    let state = magnify(
        &layout,
        24.0 * scale,
        1.0,
        &Magnifier {
            range: 144.0 * scale,
            max_scale: 1.6,
        },
    );
    scene.apply(&Frame {
        state: &state,
        hovered: None,
        lifts: &[0.0, 0.0],
        drag: None,
        target: None,
        slide: 0.0,
        snap: true,
        visible: true,
    })?;
    let icon = state.rects[0];
    assert!(visual.Size()?.X > 0.0 && visual.Size()?.X < icon.width);
    assert!(visual.Offset()?.X > icon.x);
    assert_eq!(visual.Opacity()?, 1.0);
    scene.set_progress(&gfx, [None, None].into_iter())?;
    assert!(scene.progress.iter().all(Option::is_none));
    Ok(())
}

#[test]
#[ignore = "Requires Windows desktop composition; creates no visible window"]
fn native_attention_badges_reuse_visuals_follow_drag_and_hide_without_rebuilding() -> Result<()> {
    use windows::Win32::System::WinRT::{
        CreateDispatcherQueueController, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
        DispatcherQueueOptions,
    };
    let _queue = unsafe {
        CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_STA,
        })?
    };
    let gfx = Gfx::new()?;
    for scale in [1.0, 1.25, 1.5, 2.0] {
        for (material, light) in crate::appearance::Material::ALL
            .into_iter()
            .flat_map(|material| [(material, false), (material, true)])
        {
            let layout = layout(
                &[ItemKind::Icon, ItemKind::Icon],
                &Metrics::DEFAULT.scaled(scale),
            );
            let contents = [SlotContent::default(); 2];
            let mut scene = Scene::build(
                &gfx,
                &SceneInput {
                    layout: &layout,
                    contents: &contents,
                    theme: Theme::new(Look {
                        material,
                        light,
                        glass: Glass::Blurred,
                    }),
                    scale,
                    frame: DockFrame::new(DockEdge::Bottom, (0.0, 0.0), layout.height),
                    shimmer_enabled: true,
                    remove_label: None,
                },
            )?;
            let root = scene.root.clone();
            scene.set_attention(&gfx, [true, false].into_iter())?;
            let visual = scene.attention[0]
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("missing badge"))?
                .visual
                .clone();
            scene.set_attention(&gfx, [true, false].into_iter())?;
            assert!(
                scene.attention[0]
                    .as_ref()
                    .is_some_and(|badge| badge.visual == visual)
            );
            assert!(scene.attention[1].is_none());
            let state = magnify(
                &layout,
                24.0 * scale,
                1.0,
                &Magnifier {
                    range: 144.0 * scale,
                    max_scale: 1.6,
                },
            );
            scene.apply(&Frame {
                state: &state,
                hovered: None,
                lifts: &[8.0 * scale, 0.0],
                drag: Some(Drag {
                    index: 0,
                    center: (80.0 * scale, 20.0 * scale),
                    removing: false,
                    ghost: false,
                }),
                target: None,
                slide: 0.0,
                snap: false,
                visible: true,
            })?;
            assert!(visual.IsVisible()?);
            assert!(visual.Scale()?.X > 0.0);
            scene.set_attention(&gfx, [false, false].into_iter())?;
            assert!(!visual.IsVisible()?);
            assert!(scene.root == root);
        }
    }
    Ok(())
}
