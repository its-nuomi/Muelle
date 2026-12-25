//! Retain compositor clocks and fit the existing motion into a changed bar gap.
use super::*;
use windows::{
    UI::Composition::{AnimationController, Visual},
    Win32::Foundation::{E_NOINTERFACE, E_POINTER},
};

struct Fit {
    shift: f32,
    left: f32,
    right: f32,
    insets: (f32, f32),
}

pub(super) struct Playback {
    root: ContainerVisual,
    paused: Option<Vec<AnimationController>>,
    fit: Option<Fit>,
}

impl Playback {
    pub fn new(
        root: ContainerVisual,
        path: &ContainerVisual,
        width: f32,
        body: f32,
        insets: (f32, f32),
        bar: bool,
    ) -> Result<Self> {
        let fit = bar.then_some(Fit {
            shift: 0.0,
            left: insets.0,
            right: width - body - insets.1,
            insets,
        });
        if let Some(fit) = &fit {
            let bounds = root.Properties()?;
            bounds.InsertScalar(h!("Shift"), fit.shift)?;
            bounds.InsertScalar(h!("Left"), fit.left)?;
            bounds.InsertScalar(h!("Right"), fit.right)?;
            let expression = root.Compositor()?.CreateExpressionAnimationWithExpression(h!(
                "Vector3(Clamp(mover.Offset.X + bounds.Shift, bounds.Left, bounds.Right) - mover.Offset.X, 0, 0)"
            ))?;
            expression.SetReferenceParameter(h!("mover"), path)?;
            expression.SetReferenceParameter(h!("bounds"), &bounds)?;
            root.StartAnimation(h!("Offset"), &expression)?;
        }
        Ok(Self {
            root,
            paused: None,
            fit,
        })
    }

    pub fn fit_x(&self, x: f32) -> f32 {
        self.fit
            .as_ref()
            .map_or(x, |fit| (x + fit.shift).clamp(fit.left, fit.right))
    }
}

fn controllers(visual: &Visual, out: &mut Vec<AnimationController>) -> Result<()> {
    for property in [
        h!("Offset"),
        h!("Opacity"),
        h!("Scale"),
        h!("RotationAngleInDegrees"),
    ] {
        match visual.TryGetAnimationController(property) {
            Ok(controller) => out.push(controller),
            // WinRT returns null for a missing keyframe animation or an expression.
            Err(error) if error.code().is_ok() || error.code() == E_POINTER => {}
            Err(error) => return Err(error.into()),
        }
    }
    match visual.cast::<ContainerVisual>() {
        Ok(container) => {
            let children = container.Children()?.First()?;
            while children.HasCurrent()? {
                controllers(&children.Current()?, out)?;
                children.MoveNext()?;
            }
        }
        Err(error) if error.code() == E_NOINTERFACE => {}
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

impl Companion {
    pub fn is_paused(&self) -> bool {
        self.playback.paused.is_some()
    }

    /// Idempotent; no animations are stopped or regenerated, including workouts.
    pub fn pause(&mut self) -> Result<()> {
        if self.is_paused() {
            return Ok(());
        }
        let mut paused = Vec::new();
        controllers(&self.playback.root.cast()?, &mut paused)?;
        for controller in &paused {
            controller.Pause()?;
        }
        self.playback.paused = Some(paused);
        // Hide the hit window without forgetting whether the current act is still.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            let _ = ShowWindow(self.hit, SW_HIDE);
            let _ = TRACKING.compare_exchange(
                self.hit.0 as isize,
                0,
                Ordering::Relaxed,
                Ordering::Relaxed,
            );
        }
        Ok(())
    }

    pub fn resume(&mut self) -> Result<()> {
        let Some(paused) = self.playback.paused.take() else {
            return Ok(());
        };
        for controller in paused {
            controller.Resume()?;
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.place_hit(self.still);
        Ok(())
    }

    /// Rebase the same keyframes: preserve screen position unless the new gap
    /// excludes it. A larger gap must not undo an earlier necessary adjustment.
    /// With insufficient room, leave this view paused until a later layout fits.
    pub fn reflow_bar(&mut self, place: Place) -> Result<bool> {
        if self.place == place {
            return Ok(true);
        }
        let Place::Bar {
            left,
            right,
            top,
            bottom,
        } = place
        else {
            return Ok(false);
        };
        let Some(fit) = self.playback.fit.as_ref() else {
            return Ok(false);
        };
        let width = (right - left) as f32;
        let minimum = fit.insets.0;
        let maximum = width - self.size.0 - fit.insets.1;
        if maximum < minimum {
            return Ok(false);
        }
        // Compose the old clamp with the new one, in the new window's frame.
        // This preserves EVERY point of the live trajectory without relying
        // on synchronous live readback from AnimationController.Progress.
        // Expanding the gap cannot undo a previous necessary clamp mid-act.
        let delta = (self.origin.0 - left) as f32;
        let shift = fit.shift + delta;
        let fit_left = (fit.left + delta).clamp(minimum, maximum);
        let fit_right = (fit.right + delta).clamp(minimum, maximum);
        let bounds = self.playback.root.Properties()?;
        bounds.InsertScalar(h!("Shift"), shift)?;
        bounds.InsertScalar(h!("Left"), fit_left)?;
        bounds.InsertScalar(h!("Right"), fit_right)?;
        // The compositor clamps the whole original trajectory; not a frame loop.
        unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                left,
                top,
                right - left,
                bottom - top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )?;
        }
        if let Some(fit) = self.playback.fit.as_mut() {
            fit.shift = shift;
            fit.left = fit_left;
            fit.right = fit_right;
        }
        self.origin = (left, top);
        self.place = place;
        if !self.is_paused() {
            self.place_hit(self.still);
        }
        Ok(true)
    }

    /// At an act boundary its endpoint is known. Rebase that endpoint, then
    /// let the NEXT act use the full current gap without snapping this pose.
    pub(super) fn settle_bar(&mut self) -> Result<()> {
        let Place::Bar { left, right, .. } = self.place else {
            return Ok(());
        };
        let Some(fit) = self.playback.fit.as_ref() else {
            return Ok(());
        };
        let minimum = fit.insets.0;
        let maximum = (right - left) as f32 - self.size.0 - fit.insets.1;
        self.x = self.playback.fit_x(self.x);
        self.home = minimum;
        self.away = maximum;
        if fit.shift == 0.0 && fit.left == minimum && fit.right == maximum {
            return Ok(());
        }
        let bounds = self.playback.root.Properties()?;
        bounds.InsertScalar(h!("Shift"), 0.0)?;
        bounds.InsertScalar(h!("Left"), minimum)?;
        bounds.InsertScalar(h!("Right"), maximum)?;
        if let Some(fit) = self.playback.fit.as_mut() {
            fit.shift = 0.0;
            fit.left = minimum;
            fit.right = maximum;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "playback/tests.rs"]
mod tests;
