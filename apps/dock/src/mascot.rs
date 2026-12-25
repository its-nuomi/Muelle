//! The mascot: Claude's crab, a tabby cat, a fox, a capybara, a mochi or a
//! chibi girl or Santa, in pixel art. All share the same event acts and optional quiet
//! companion choreography (see `companion`).
//!
//! Cost: nothing while it is away. An act creates a small click-through
//! window, hands the whole choreography to the compositor as keyframe
//! animations (the body slides smoothly, the legs step at 8 fps, as pixel
//! art does) and is destroyed when it ends. The dock only checks, every
//! 50 ms of those few seconds, whether the pointer is on the crab, so it can
//! react.
//!
//! This file plays an event act (`Mascot`). What it draws comes from `art`,
//! the shared renderer, and one file per character (`crab`, `cat`, `fox`,
//! `capybara`, `mochi`, `girl`, `santa`); what it plays, from `script`; where,
//! from `placement`. The quiet companion and its acts live in `companion`,
//! `workout` and `groove`.

#[path = "mascot/art.rs"]
mod art;
#[path = "mascot/capybara.rs"]
mod capybara;
#[path = "mascot/cat.rs"]
mod cat;
#[path = "mascot/companion.rs"]
pub mod companion;
#[path = "mascot/crab.rs"]
mod crab;
#[path = "mascot/desk.rs"]
mod desk;
#[path = "mascot/fox.rs"]
mod fox;
#[path = "mascot/girl.rs"]
mod girl;
#[path = "mascot/groove.rs"]
pub(crate) mod groove;
#[path = "mascot/mochi.rs"]
mod mochi;
#[path = "mascot/placement.rs"]
mod placement;
#[cfg(test)]
#[path = "mascot/preview_tests.rs"]
mod preview_tests;
#[path = "mascot/santa.rs"]
mod santa;
#[path = "mascot/script.rs"]
mod script;
#[cfg(test)]
#[path = "mascot/tests.rs"]
mod tests;
#[path = "mascot/workout.rs"]
pub(crate) mod workout;

use std::time::{Duration, Instant};

use anyhow::Result;
pub use muelle_config::MascotCharacter as Character;
use muelle_shell::icons::IconImage;
use windows::{
    Foundation::TimeSpan,
    UI::Composition::{
        CompositionEasingFunction, CompositionStretch, ContainerVisual,
        Desktop::DesktopWindowTarget, SpriteVisual, Visual,
    },
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SW_SHOWNOACTIVATE,
            SetWindowDisplayAffinity, ShowWindow, WDA_EXCLUDEFROMCAPTURE, WNDCLASSW, WS_EX_LAYERED,
            WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
            WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
    core::{HSTRING, Interface, h, w},
};
use windows_numerics::{Vector2, Vector3};

use crate::gfx::Gfx;
pub use art::Face;
/// The fitness preview's exporter draws with the production sprites.
#[cfg(test)]
pub(crate) use art::workout_image;
use art::{Emote, emote_image, pose_image, pose_image_sized};
pub use placement::Place;
use placement::Turn;
pub use script::Act;
use script::{HOP, POP, STEP_FPS, Script};

/* ---------------------------------------------------------------- Mascot */

pub struct Mascot {
    hwnd: HWND,
    _target: DesktopWindowTarget,
    reaction: ContainerVisual,
    poke_heart: SpriteVisual,
    script: Script,
    started: Instant,
    /// The window's top-left corner on screen, and the crab's size.
    origin: POINT,
    /// How the upright scene sits in the window.
    turn: Turn,
    crab: (f32, f32),
    crab_top: f32,
    cell: f32,
    last_poke: Option<Instant>,
}

impl Mascot {
    /// `character` plays `act` at `place`. `scale` is the monitor's (1.0 at
    /// 100 %).
    pub fn play(
        gfx: &Gfx,
        character: Character,
        act: Act,
        place: Place,
        scale: f32,
    ) -> Option<Self> {
        match Self::build(gfx, character, act, place, scale) {
            Ok(mascot) => Some(mascot),
            Err(error) => {
                muelle_shell::log::line(&format!("mascota: {error:#}"));
                None
            }
        }
    }

    fn build(gfx: &Gfx, character: Character, act: Act, place: Place, scale: f32) -> Result<Self> {
        let placement::Geometry {
            rect,
            turn,
            crab,
            crab_top,
            cell,
            ..
        } = placement::Geometry::new(character, place, scale);
        let script = Script::new(act, turn.width, crab.0);

        let hwnd = create_window(rect, None, place)?;
        let built = || -> Result<(DesktopWindowTarget, ContainerVisual, SpriteVisual)> {
            // SAFETY: `hwnd` is the live window created above.
            let target = unsafe {
                gfx.compositor
                    .cast::<ICompositorDesktopInterop>()?
                    .CreateDesktopWindowTarget(hwnd, true)?
            };
            let (root, reaction, poke_heart) =
                choreograph(gfx, character, &script, crab, crab_top, cell)?;
            if let Some(matrix) = turn.matrix() {
                root.SetTransformMatrix(matrix)?;
            }
            target.SetRoot(&root)?;
            Ok((target, reaction, poke_heart))
        };
        let (target, reaction, poke_heart) = match built() {
            Ok(parts) => parts,
            Err(error) => {
                // SAFETY: Our own window, created above.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(error);
            }
        };
        // SAFETY: Our own window; shown without taking the focus.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(Self {
            hwnd,
            _target: target,
            reaction,
            poke_heart,
            script,
            started: Instant::now(),
            origin: POINT {
                x: rect.left,
                y: rect.top,
            },
            turn,
            crab,
            crab_top,
            cell,
            last_poke: None,
        })
    }

    /// `true` once the act is over and the crab can go.
    pub fn finished(&self) -> bool {
        self.started.elapsed() >= Duration::from_secs_f32(self.script.seconds)
    }

    /// The pointer at `point`: if it is on the crab, a hop and a heart.
    pub fn poke(&mut self, gfx: &Gfx, point: POINT) {
        let t = self.started.elapsed().as_secs_f32();
        // Not while popping in or out.
        if t < POP || t > self.script.seconds - POP {
            return;
        }
        if self
            .last_poke
            .is_some_and(|last| last.elapsed() < Duration::from_millis(900))
        {
            return;
        }
        // Compared in the upright scene, whichever way the window holds it.
        let left = self.script.x_at(t);
        let top = self.crab_top;
        let (x, y) = self.turn.to_scene(
            (point.x - self.origin.x) as f32,
            (point.y - self.origin.y) as f32,
        );
        if x < left
            || x >= left + self.crab.0
            || y < top - 3.0 * self.cell
            || y >= top + self.crab.1
        {
            return;
        }
        self.last_poke = Some(Instant::now());
        let _ = react(
            gfx,
            &self.reaction,
            &self.poke_heart,
            self.cell,
            self.crab_top,
        );
    }
}

impl Drop for Mascot {
    fn drop(&mut self) {
        // SAFETY: Our own window, destroyed once.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// The visual tree and its animations:
///
/// root → path (slides along the act's path)
///          ├ hop (hops, trembles, pops in and out)
///          │   └ reaction (pointer squash and stretch)
///          │       └ one sprite per face and leg pose, switched on and off
///          ├ emote (rises and fades)
///          └ poke heart (only on a poke)
fn choreograph(
    gfx: &Gfx,
    character: Character,
    script: &Script,
    crab: (f32, f32),
    crab_top: f32,
    cell: f32,
) -> Result<(ContainerVisual, ContainerVisual, SpriteVisual)> {
    let c = &gfx.compositor;
    let seconds = script.seconds;
    let duration = TimeSpan {
        Duration: (seconds as f64 * 1e7) as i64,
    };
    let at = |t: f32| (t / seconds).clamp(0.0, 1.0);
    let linear: CompositionEasingFunction = c.CreateLinearEasingFunction()?.cast()?;
    let out: CompositionEasingFunction = c
        .CreateCubicBezierEasingFunction(Vector2::new(0.2, 0.9), Vector2::new(0.3, 1.0))?
        .cast()?;
    let cell_px = cell as u32;

    let root = c.CreateContainerVisual()?;
    root.SetRelativeSizeAdjustment(Vector2::new(1.0, 1.0))?;
    let path = c.CreateContainerVisual()?;
    path.SetSize(Vector2::new(crab.0, crab_top + crab.1))?;
    root.Children()?.InsertAtTop(&path)?;

    // The walk: the left edge along the path, linear between its points.
    let slide = c.CreateVector3KeyFrameAnimation()?;
    slide.SetDuration(duration)?;
    for &(time, x) in &script.path {
        slide.InsertKeyFrameWithEasingFunction(at(time), Vector3::new(x, 0.0, 0.0), &linear)?;
    }
    if script.path.len() == 1 {
        path.SetOffset(Vector3::new(script.path[0].1, 0.0, 0.0))?;
    } else {
        path.StartAnimation(h!("Offset"), &slide)?;
    }

    // Hops, trembling, and the pop in and out (scale from the feet).
    let hop = c.CreateContainerVisual()?;
    hop.SetSize(Vector2::new(crab.0, crab.1))?;
    hop.SetOffset(Vector3::new(0.0, crab_top, 0.0))?;
    hop.SetCenterPoint(Vector3::new(crab.0 / 2.0, crab.1, 0.0))?;
    path.Children()?.InsertAtTop(&hop)?;

    let lift = c.CreateVector3KeyFrameAnimation()?;
    lift.SetDuration(duration)?;
    lift.InsertKeyFrame(0.0, Vector3::new(0.0, crab_top, 0.0))?;
    for &(start, height) in &script.hops {
        let up = Vector3::new(0.0, crab_top - height * cell, 0.0);
        let down = Vector3::new(0.0, crab_top, 0.0);
        lift.InsertKeyFrameWithEasingFunction(at(start), down, &linear)?;
        lift.InsertKeyFrameWithEasingFunction(at(start + HOP * 0.45), up, &out)?;
        lift.InsertKeyFrameWithEasingFunction(at(start + HOP), down, &linear)?;
    }
    if let Some((from, to)) = script.shake {
        // A cell either way, twelve times a second.
        let mut t = from;
        let mut side = 1.0;
        lift.InsertKeyFrameWithEasingFunction(at(from), Vector3::new(0.0, crab_top, 0.0), &linear)?;
        while t < to {
            t += 1.0 / 12.0;
            lift.InsertKeyFrameWithEasingFunction(
                at(t),
                Vector3::new(side * cell * 0.5, crab_top, 0.0),
                &linear,
            )?;
            side = -side;
        }
        lift.InsertKeyFrameWithEasingFunction(
            at(t + 0.05),
            Vector3::new(0.0, crab_top, 0.0),
            &linear,
        )?;
    }
    lift.InsertKeyFrame(1.0, Vector3::new(0.0, crab_top, 0.0))?;
    hop.StartAnimation(h!("Offset"), &lift)?;

    let pop = c.CreateVector3KeyFrameAnimation()?;
    pop.SetDuration(duration)?;
    pop.InsertKeyFrame(0.0, Vector3::new(0.0, 0.0, 1.0))?;
    pop.InsertKeyFrameWithEasingFunction(at(POP * 0.7), Vector3::new(1.15, 1.15, 1.0), &out)?;
    pop.InsertKeyFrameWithEasingFunction(at(POP), Vector3::new(1.0, 1.0, 1.0), &linear)?;
    pop.InsertKeyFrameWithEasingFunction(at(seconds - POP), Vector3::new(1.0, 1.0, 1.0), &linear)?;
    pop.InsertKeyFrameWithEasingFunction(at(seconds), Vector3::new(0.0, 0.0, 1.0), &linear)?;
    hop.StartAnimation(h!("Scale"), &pop)?;

    // Faces and steps: every pose the act uses is a sprite, shown only
    // while it is current. Sampled at the step rate, cut, not faded.
    let mut poses: Vec<(Face, bool)> = Vec::new();
    let samples = (seconds * STEP_FPS).ceil() as u32 + 1;
    let timeline: Vec<(f32, (Face, bool))> = (0..samples)
        .map(|index| {
            let t = (index as f32 / STEP_FPS).min(seconds);
            (t, (script.face_at(t), script.step_at(t)))
        })
        .collect();
    for (_, pose) in &timeline {
        if !poses.contains(pose) {
            poses.push(*pose);
        }
    }
    // Pointer reactions have their own transform, so they cannot replace the
    // act's entry/exit Scale animation or leave the mascot visible at the end.
    let reaction = c.CreateContainerVisual()?;
    reaction.SetSize(Vector2::new(crab.0, crab.1))?;
    reaction.SetCenterPoint(Vector3::new(crab.0 / 2.0, crab.1, 0.0))?;
    hop.Children()?.InsertAtTop(&reaction)?;
    let poses_layer = reaction.Children()?;
    for pose in &poses {
        let sprite = sprite(gfx, &pose_image(character, pose.0, pose.1, cell_px))?;
        poses_layer.InsertAtTop(&sprite)?;
        let shown = c.CreateScalarKeyFrameAnimation()?;
        shown.SetDuration(duration)?;
        let mut current = timeline.first().map(|(_, first)| first == pose);
        shown.InsertKeyFrame(0.0, if current == Some(true) { 1.0 } else { 0.0 })?;
        for (t, at_pose) in &timeline {
            let visible = at_pose == pose;
            if Some(visible) != current {
                let value = if visible { 1.0 } else { 0.0 };
                shown.InsertKeyFrameWithEasingFunction(
                    (at(*t) - 0.0005).max(0.0),
                    if visible { 0.0 } else { 1.0 },
                    &linear,
                )?;
                shown.InsertKeyFrameWithEasingFunction(at(*t), value, &linear)?;
                current = Some(visible);
            }
        }
        sprite.StartAnimation(h!("Opacity"), &shown)?;
    }

    // The emote rises from above the head and fades.
    if let Some((emote, from, to)) = script.emote {
        let sprite = sprite(gfx, &emote_image(emote, cell_px))?;
        let size = sprite.Size()?;
        let x = (crab.0 - size.X) / 2.0
            + if emote == Emote::Sleep {
                4.0 * cell
            } else {
                0.0
            };
        let start = crab_top - size.Y - cell;
        sprite.SetOffset(Vector3::new(x, start, 0.0))?;
        path.Children()?.InsertAtTop(&sprite)?;
        let rise = c.CreateVector3KeyFrameAnimation()?;
        rise.SetDuration(duration)?;
        rise.InsertKeyFrame(0.0, Vector3::new(x, start, 0.0))?;
        rise.InsertKeyFrameWithEasingFunction(at(from), Vector3::new(x, start, 0.0), &linear)?;
        rise.InsertKeyFrameWithEasingFunction(
            at(to),
            Vector3::new(x, start - 5.0 * cell, 0.0),
            &out,
        )?;
        rise.InsertKeyFrame(1.0, Vector3::new(x, start - 5.0 * cell, 0.0))?;
        sprite.StartAnimation(h!("Offset"), &rise)?;
        let fade = c.CreateScalarKeyFrameAnimation()?;
        fade.SetDuration(duration)?;
        fade.InsertKeyFrame(0.0, 0.0)?;
        fade.InsertKeyFrameWithEasingFunction(at(from), 0.0, &linear)?;
        fade.InsertKeyFrameWithEasingFunction(at(from + 0.15), 1.0, &linear)?;
        fade.InsertKeyFrameWithEasingFunction(at(to - 0.3), 1.0, &linear)?;
        fade.InsertKeyFrameWithEasingFunction(at(to), 0.0, &linear)?;
        fade.InsertKeyFrame(1.0, 0.0)?;
        sprite.StartAnimation(h!("Opacity"), &fade)?;
    }

    let poke_heart = sprite(gfx, &emote_image(Emote::Heart, cell_px))?;
    poke_heart.SetOpacity(0.0)?;
    path.Children()?.InsertAtTop(&poke_heart)?;
    Ok((root, reaction, poke_heart))
}

/// A poke: a quick hop and a heart above the head.
fn react(
    gfx: &Gfx,
    reaction: &ContainerVisual,
    heart: &SpriteVisual,
    cell: f32,
    crab_top: f32,
) -> Result<()> {
    let c = &gfx.compositor;
    let duration = TimeSpan {
        Duration: 6_500_000,
    };
    // The hop container's own animation keeps running; this one adds a
    // short squash and stretch on top, through the scale.
    let squash = c.CreateVector3KeyFrameAnimation()?;
    squash.SetDuration(TimeSpan {
        Duration: 3_500_000,
    })?;
    squash.InsertKeyFrame(0.0, Vector3::new(1.0, 1.0, 1.0))?;
    squash.InsertKeyFrame(0.25, Vector3::new(1.12, 0.86, 1.0))?;
    squash.InsertKeyFrame(0.6, Vector3::new(0.92, 1.12, 1.0))?;
    squash.InsertKeyFrame(1.0, Vector3::new(1.0, 1.0, 1.0))?;
    reaction.StartAnimation(h!("Scale"), &squash)?;

    let size = heart.Size()?;
    let hop_size = reaction.Size()?;
    let x = (hop_size.X - size.X) / 2.0;
    let start = crab_top - size.Y - cell;
    let rise = c.CreateVector3KeyFrameAnimation()?;
    rise.SetDuration(duration)?;
    rise.InsertKeyFrame(0.0, Vector3::new(x, start, 0.0))?;
    rise.InsertKeyFrame(1.0, Vector3::new(x, start - 6.0 * cell, 0.0))?;
    heart.StartAnimation(h!("Offset"), &rise)?;
    let fade = c.CreateScalarKeyFrameAnimation()?;
    fade.SetDuration(duration)?;
    fade.InsertKeyFrame(0.0, 1.0)?;
    fade.InsertKeyFrame(0.65, 1.0)?;
    fade.InsertKeyFrame(1.0, 0.0)?;
    heart.StartAnimation(h!("Opacity"), &fade)?;
    Ok(())
}

/// A sprite showing `image` at its exact size, never smoothed.
/// `character` happy, a pixel a cell, for its postcards.
pub fn portrait(character: Character) -> IconImage {
    pose_image(character, Face::Happy, false, 1)
}

fn sprite(gfx: &Gfx, image: &IconImage) -> Result<SpriteVisual> {
    let c = &gfx.compositor;
    let brush = c.CreateSurfaceBrushWithSurface(&gfx.image_surface(image)?)?;
    brush.SetStretch(CompositionStretch::None)?;
    brush.SetBitmapInterpolationMode(
        windows::UI::Composition::CompositionBitmapInterpolationMode::NearestNeighbor,
    )?;
    let sprite = c.CreateSpriteVisual()?;
    sprite.SetBrush(&brush)?;
    sprite.SetSize(Vector2::new(image.width as f32, image.height as f32))?;
    let _: &Visual = &sprite.cast()?;
    Ok(sprite)
}

/// `owner`, when given, keeps the window above it (the menu bar, which
/// raises itself whenever it redraws).
///
/// On the dock the window is left out of screenshots and screen recordings,
/// where it would stand in front of the dock: it still shows on screen, and
/// a capture shows what is behind it (`spike_capture_exclude`). Under or in
/// the menu bar it is captured as usual. A window is made for one place (a
/// trip makes a new one), so this is decided once, here, and costs nothing
/// after. Before Windows 10 2004 the call fails and the window is captured.
fn create_window(rect: RECT, owner: Option<HWND>, place: Place) -> Result<HWND> {
    static CLASS: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    let class = w!("MuelleMascot");
    // SAFETY: The class is registered once; the window is destroyed by
    // `Mascot::drop`, or by the caller if building the act fails.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        CLASS.get_or_init(|| {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(mascot_proc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
        });
        // Click-through: the crab never takes a click from what is under it.
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE,
            class,
            &HSTRING::new(),
            WS_POPUP,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            owner,
            None,
            Some(instance.into()),
            None,
        )?;
        if matches!(place, Place::Along { .. }) {
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        }
        Ok(hwnd)
    }
}

unsafe extern "system" fn mascot_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: Default handling for our own window.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}
