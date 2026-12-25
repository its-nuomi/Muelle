//! Three controlled curls: cached art and compositor keyframes, no frame timer.
use super::{
    Character, Gfx,
    art::{Face, cells, shrink, workout_image},
    sprite,
};
use anyhow::Result;
use std::time::Duration;
use windows::{
    Foundation::TimeSpan,
    UI::{
        Color,
        Composition::{ContainerVisual, ShapeVisual, SpriteVisual, Visual},
    },
    core::{HSTRING, Interface},
};
use windows_numerics::{Vector2, Vector3};

pub const DURATION: Duration = Duration::from_millis(6600);

#[derive(Clone, Copy)]
pub(crate) struct Pose {
    pub body_y: f32,
    pub body_scale: f32,
    pub bar_y: f32,
    pub lift: f32,
    pub face: usize,
    pub alpha: f32,
}

/// Landmarks are in each sprite's own cell grid. Head/ear/hat height is
/// unrelated to where a torso can hold a bar, especially in the girl and Santa.
#[derive(Clone, Copy)]
pub(crate) struct Rig {
    pub size: (f32, f32),
    pub center: f32,
    pub shoulders: [Vector2; 2],
    pub grips: [f32; 2],
    pub low: f32,
    pub high: f32,
    pub bar_size: (f32, f32),
    pub thickness: f32,
}

impl Rig {
    pub fn new(character: Character, size: (f32, f32), room: f32) -> Self {
        let (columns, rows) = cells(character);
        let (sx, sy) = (size.0 / columns as f32, size.1 / rows as f32);
        let (center, shoulders, grips, low, high, width, plate, arm) = match character {
            Character::Crab => (
                11.0,
                [(4.0, 9.2), (18.0, 9.2)],
                [7.0, 15.0],
                13.0,
                10.9,
                28.0,
                3.6,
                0.9,
            ),
            Character::Cat => (
                11.5,
                [(6.2, 13.7), (17.0, 13.7)],
                [7.3, 15.7],
                16.4,
                15.5,
                29.0,
                4.5,
                0.9,
            ),
            Character::Fox => (
                11.5,
                [(6.0, 14.0), (17.0, 14.0)],
                [7.0, 16.0],
                19.2,
                15.8,
                30.0,
                5.0,
                0.95,
            ),
            Character::Capybara => (
                12.0,
                [(3.5, 14.0), (20.0, 14.1)],
                [6.0, 18.0],
                18.2,
                15.6,
                31.0,
                4.8,
                1.0,
            ),
            Character::Mochi => (
                11.5,
                [(4.0, 10.2), (19.0, 10.2)],
                [7.0, 16.0],
                12.8,
                11.5,
                29.0,
                3.8,
                0.9,
            ),
            Character::Girl => (
                13.0,
                [(7.0, 20.5), (18.8, 20.5)],
                [9.0, 17.0],
                23.6,
                21.8,
                30.0,
                4.0,
                0.85,
            ),
            Character::Santa => (
                12.0,
                [(6.0, 23.0), (18.0, 23.0)],
                [7.5, 16.5],
                26.6,
                24.7,
                31.0,
                4.2,
                1.0,
            ),
        };
        let center = center * sx;
        let thickness = (arm * sy).max(1.5);
        // A narrow Dock must contain both the sprite and its asymmetrical bar.
        let margin = (room - size.0).max(0.0);
        let width = (width * sx)
            .min(room)
            .min(2.0 * (center.min(size.0 - center) + margin))
            .floor();
        let palm = thickness * 0.675 + 0.1;
        let grip_left = center - width * 0.265 + palm;
        let grip_right = center + width * 0.265 - palm;
        let plate_height = (plate * sy).round().max(3.0);
        let low = (low * sy).min(size.1 - plate_height / 2.0);
        Self {
            size,
            center,
            shoulders: shoulders.map(|(x, y)| Vector2::new(x * sx, y * sy)),
            grips: grips.map(|x| (x * sx).clamp(grip_left, grip_right)),
            low,
            high: (high * sy).min(low),
            bar_size: (width, plate_height),
            thickness,
        }
    }

    pub fn pose(self, time: f32) -> Pose {
        let phase = ((time - 0.08) / 0.80).clamp(0.0, 1.0) * 3.0;
        let lift = (0.5 - 0.5 * (phase * std::f32::consts::TAU).cos()).max(0.0);
        let alpha = (time / 0.06).min((1.0 - time) / 0.07).clamp(0.0, 1.0);
        let squat = (1.0 - lift) * 0.045 * alpha;
        Pose {
            body_y: self.size.1 * squat,
            body_scale: 1.0 - squat,
            bar_y: self.low + (self.high - self.low) * lift,
            lift,
            alpha,
            face: if time > 0.90 {
                2
            } else if lift > 0.3 {
                1
            } else {
                0
            },
        }
    }

    pub fn limb(self, pose: Pose, index: usize) -> (Vector3, f32, f32) {
        let side = index / 2;
        let shoulder = self.shoulders[side];
        // The attachment follows exactly the body's feet-anchored squat.
        let shoulder = Vector2::new(shoulder.X, shoulder.Y * pose.body_scale + pose.body_y);
        let outward = if side == 0 { -1.0 } else { 1.0 };
        let elbow = Vector2::new(
            shoulder.X + outward * self.thickness * 0.8,
            self.low * 0.75 + self.high * 0.25 - pose.lift * self.thickness * 0.15,
        );
        let hand = Vector2::new(self.grips[side], pose.bar_y);
        let (a, b) = if index.is_multiple_of(2) {
            (shoulder, elbow)
        } else {
            (elbow, hand)
        };
        let (dx, dy) = (b.X - a.X, b.Y - a.Y);
        (
            Vector3::new(a.X, a.Y, 0.0),
            (-dx).atan2(dy).to_degrees(),
            dx.hypot(dy) / 10.0,
        )
    }

    pub fn hand(self, pose: Pose, side: usize) -> Vector3 {
        Vector3::new(self.grips[side], pose.bar_y - self.thickness * 0.6, 0.0)
    }

    pub fn bar(self, pose: Pose) -> Vector3 {
        Vector3::new(
            self.center - self.bar_size.0 / 2.0,
            pose.bar_y - self.bar_size.1 / 2.0,
            0.0,
        )
    }

    pub fn insets(self) -> (f32, f32) {
        (
            (self.bar_size.0 / 2.0 - self.center).max(0.0),
            (self.center + self.bar_size.0 / 2.0 - self.size.0).max(0.0),
        )
    }
}

pub(crate) fn hand_color(character: Character) -> Color {
    let (r, g, b) = match character {
        Character::Crab => (232, 116, 64),
        Character::Cat => (246, 170, 78),
        Character::Fox => (238, 112, 38),
        Character::Capybara => (226, 150, 86),
        Character::Mochi => (246, 245, 252),
        Character::Girl => (255, 228, 210),
        Character::Santa => (255, 182, 122),
    };
    Color {
        A: 255,
        R: r,
        G: g,
        B: b,
    }
}

pub struct Workout {
    pub root: ContainerVisual,
    body: ContainerVisual,
    faces: [SpriteVisual; 3],
    arms: [ShapeVisual; 4],
    hands: [ShapeVisual; 2],
    bar: SpriteVisual,
    pub rig: Rig,
}

impl Workout {
    pub fn new(
        gfx: &Gfx,
        character: Character,
        size: (f32, f32),
        cell: u32,
        room: f32,
    ) -> Result<Self> {
        let rig = Rig::new(character, size, room);
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        root.SetSize(Vector2::new(size.0, size.1))?;
        root.SetOpacity(0.0)?;
        let body = c.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&body)?;
        let faces = [Face::Neutral, Face::Sleep, Face::Happy].map(|face| {
            let image = workout_image(character, face, cell);
            let image = if (image.width, image.height) == (size.0 as u32, size.1 as u32) {
                image
            } else {
                shrink(
                    &workout_image(character, face, 8),
                    size.0 as u32,
                    size.1 as u32,
                )
            };
            let visual = sprite(gfx, &image)?;
            body.Children()?.InsertAtTop(&visual)?;
            Ok::<_, anyhow::Error>(visual)
        });
        let [a, b, d] = faces;
        let faces = [a?, b?, d?];
        let color = hand_color(character);
        let thickness = rig.thickness;
        let capsule = |width: f32, height: f32, jointed: bool| -> Result<ShapeVisual> {
            let visual = c.CreateShapeVisual()?;
            let geometry = c.CreateRoundedRectangleGeometry()?;
            geometry.SetSize(Vector2::new(
                width,
                height + if jointed { width } else { 0.0 },
            ))?;
            if jointed {
                // Round caps meet at the shoulder, elbow and palm landmarks.
                geometry.SetOffset(Vector2::new(0.0, -width / 2.0))?;
            }
            geometry.SetCornerRadius(Vector2::new(width / 2.0, width / 2.0))?;
            let shape = c.CreateSpriteShapeWithGeometry(&geometry)?;
            shape.SetFillBrush(&c.CreateColorBrushWithColor(color)?)?;
            let outline = Color {
                A: 220,
                R: 63,
                G: 38,
                B: 35,
            };
            shape.SetStrokeBrush(&c.CreateColorBrushWithColor(outline)?)?;
            shape.SetStrokeThickness((thickness * 0.20).max(0.6))?;
            visual.Shapes()?.Append(&shape)?;
            visual.SetSize(Vector2::new(width, height))?;
            visual.SetAnchorPoint(Vector2::new(0.5, 0.0))?;
            visual.SetCenterPoint(Vector3::new(width / 2.0, 0.0, 0.0))?;
            root.Children()?.InsertAtTop(&visual)?;
            Ok(visual)
        };
        let arms = [
            capsule(thickness, 10.0, true)?,
            capsule(thickness, 10.0, true)?,
            capsule(thickness, 10.0, true)?,
            capsule(thickness, 10.0, true)?,
        ];
        let bar_size = rig.bar_size;
        let bar = c.CreateSpriteVisual()?;
        bar.SetBrush(&gfx.barbell_brush(bar_size.0 as u32, bar_size.1 as u32)?)?;
        bar.SetSize(Vector2::new(bar_size.0, bar_size.1))?;
        root.Children()?.InsertAtTop(&bar)?;
        let hands = [
            capsule(thickness * 1.35, thickness * 1.20, false)?,
            capsule(thickness * 1.35, thickness * 1.20, false)?,
        ];
        Ok(Self {
            root,
            body,
            faces,
            arms,
            hands,
            bar,
            rig,
        })
    }

    pub fn start(&self, gfx: &Gfx) -> Result<()> {
        let frames: Vec<_> = (0..=120)
            .map(|i| {
                let t = i as f32 / 120.0;
                (t, self.rig.pose(t))
            })
            .collect();
        let time = TimeSpan {
            Duration: DURATION.as_micros() as i64 * 10,
        };
        let vector =
            |visual: &Visual, property: &str, value: &dyn Fn(Pose) -> Vector3| -> Result<()> {
                let animation = gfx.compositor.CreateVector3KeyFrameAnimation()?;
                animation.SetDuration(time)?;
                for &(t, p) in &frames {
                    animation.InsertKeyFrame(t, value(p))?;
                }
                visual.StartAnimation(&HSTRING::from(property), &animation)?;
                Ok(())
            };
        let scalar =
            |visual: &Visual, property: &str, value: &dyn Fn(f32, Pose) -> f32| -> Result<()> {
                let animation = gfx.compositor.CreateScalarKeyFrameAnimation()?;
                animation.SetDuration(time)?;
                for &(t, p) in &frames {
                    animation.InsertKeyFrame(t, value(t, p))?;
                }
                visual.StartAnimation(&HSTRING::from(property), &animation)?;
                Ok(())
            };
        vector(&self.body.cast()?, "Scale", &|p| {
            Vector3::new(1.0, p.body_scale, 1.0)
        })?;
        vector(&self.body.cast()?, "Offset", &|p| {
            Vector3::new(0.0, p.body_y, 0.0)
        })?;
        for (index, visual) in self.faces.iter().enumerate() {
            scalar(&visual.cast()?, "Opacity", &|_, p| {
                if p.face == index { 1.0 } else { 0.0 }
            })?;
        }
        for (i, visual) in self.arms.iter().enumerate() {
            scalar(&visual.cast()?, "Opacity", &|_, p| p.alpha)?;
            vector(&visual.cast()?, "Offset", &|p| self.rig.limb(p, i).0)?;
            scalar(&visual.cast()?, "RotationAngleInDegrees", &|_, p| {
                self.rig.limb(p, i).1
            })?;
            vector(&visual.cast()?, "Scale", &|p| {
                Vector3::new(1.0, self.rig.limb(p, i).2, 1.0)
            })?;
        }
        vector(&self.bar.cast()?, "Offset", &|p| self.rig.bar(p))?;
        scalar(&self.bar.cast()?, "Opacity", &|_, p| p.alpha)?;
        for (i, hand) in self.hands.iter().enumerate() {
            scalar(&hand.cast()?, "Opacity", &|_, p| p.alpha)?;
            vector(&hand.cast()?, "Offset", &|p| self.rig.hand(p, i))?;
        }
        self.root.SetOpacity(1.0)?;
        Ok(())
    }

    pub fn stop(&self) -> Result<()> {
        if self.root.Opacity()? == 0.0 {
            return Ok(());
        }
        let mut visuals: Vec<Visual> = vec![self.root.cast()?, self.body.cast()?, self.bar.cast()?];
        for face in &self.faces {
            visuals.push(face.cast()?);
        }
        for arm in &self.arms {
            visuals.push(arm.cast()?);
        }
        for hand in &self.hands {
            visuals.push(hand.cast()?);
        }
        for visual in visuals {
            for property in ["Offset", "Scale", "Opacity", "RotationAngleInDegrees"] {
                visual.StopAnimation(&HSTRING::from(property))?;
            }
        }
        self.root.SetOpacity(0.0)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_workouts_fit_the_real_bar_geometry_at_small_and_large_dpi() {
        use super::super::{Place, placement::Geometry};
        for character in [
            Character::Crab,
            Character::Cat,
            Character::Fox,
            Character::Capybara,
            Character::Mochi,
            Character::Girl,
            Character::Santa,
        ] {
            for height in [22.0, 28.0, 36.0] {
                for scale in [1.0, 1.25, 2.0] {
                    let height = (height * scale) as i32;
                    let geometry = Geometry::new(
                        character,
                        Place::Bar {
                            left: 0,
                            right: 400,
                            top: 0,
                            bottom: height,
                        },
                        scale,
                    );
                    let rig = Rig::new(character, geometry.crab, geometry.turn.width);
                    let (left, right) = rig.insets();
                    assert!(left + geometry.crab.0 + right <= geometry.turn.width);
                    for frame in 0..=132 {
                        let pose = rig.pose(frame as f32 / 132.0);
                        let bar = rig.bar(pose);
                        assert!(bar.Y >= 0.0, "{character:?}: plates above the sprite");
                        assert!(
                            geometry.crab_top + bar.Y + rig.bar_size.1 <= height as f32 - 1.5,
                            "{character:?}: plates below the menu bar"
                        );
                        for side in 0..2 {
                            let palm = rig.hand(pose, side);
                            assert!(
                                palm.X - rig.thickness * 0.675
                                    >= bar.X + rig.bar_size.0 * 0.235 - 0.01
                            );
                            assert!(
                                palm.X + rig.thickness * 0.675
                                    <= bar.X + rig.bar_size.0 * 0.765 + 0.01
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_character_keeps_the_weights_below_its_face_and_above_the_floor() {
        for (character, face_bottom) in [
            (Character::Crab, 9.0),
            (Character::Cat, 13.0),
            (Character::Fox, 13.0),
            (Character::Capybara, 12.0),
            (Character::Mochi, 9.0),
            (Character::Girl, 19.0),
            (Character::Santa, 22.0),
        ] {
            let (columns, rows) = cells(character);
            for cell in [2.0, 3.0, 4.0, 5.0] {
                let size = (columns as f32 * cell, rows as f32 * cell);
                for room in [size.0, size.0 * 2.0, 800.0] {
                    let rig = Rig::new(character, size, room);
                    let (left, right) = rig.insets();
                    assert!(left + size.0 + right <= room + 0.01);
                    for frame in 0..=132 {
                        let p = rig.pose(frame as f32 / 132.0);
                        let bar = rig.bar(p);
                        assert!(
                            bar.Y >= face_bottom * cell,
                            "{character:?}: the plates cover its face"
                        );
                        assert!(
                            bar.Y + rig.bar_size.1 <= size.1,
                            "{character:?}: the plates are clipped by the floor"
                        );
                        for side in 0..2 {
                            let hand = rig.hand(p, side);
                            assert!((hand.Y + rig.thickness * 0.6 - p.bar_y).abs() < 0.001);
                            // Keep the whole palm on the bare shaft, between
                            // the inside faces of the two stacks of plates.
                            assert!(
                                hand.X - rig.thickness * 0.675 >= bar.X + rig.bar_size.0 * 0.235
                            );
                            assert!(
                                hand.X + rig.thickness * 0.675 <= bar.X + rig.bar_size.0 * 0.765
                            );
                            let (offset, angle, length) = rig.limb(p, side * 2 + 1);
                            let angle = angle.to_radians();
                            assert!(
                                (offset.X - angle.sin() * length * 10.0 - hand.X).abs() < 0.001
                            );
                            assert!(
                                (offset.Y + angle.cos() * length * 10.0 - p.bar_y).abs() < 0.001
                            );
                            let shoulder = rig.limb(p, side * 2).0;
                            assert!(
                                (shoulder.Y - (rig.shoulders[side].Y * p.body_scale + p.body_y))
                                    .abs()
                                    < 0.001
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn workout_sprites_do_not_keep_the_resting_fists_or_crab_claws() {
        let girl = workout_image(Character::Girl, Face::Neutral, 1);
        for y in 22..25 {
            for x in (8..12).chain(15..19) {
                let at = (y * girl.width as usize + x) * 4;
                let p = &girl.bgra[at..at + 4];
                assert_ne!(
                    p,
                    &[210, 228, 255, 255],
                    "resting girl fist remained under the animated hand"
                );
                assert_ne!(p, &[182, 202, 247, 255]);
            }
        }
        let crab = workout_image(Character::Crab, Face::Neutral, 1);
        for y in 5..9 {
            for x in (0..3).chain(19..22) {
                assert_eq!(crab.bgra[(y * crab.width as usize + x) * 4 + 3], 0);
            }
        }
    }
    #[test]
    fn three_repetitions_keep_feet_planted_and_finish_with_the_weight_down() {
        let h = 58.0;
        let rig = Rig::new(Character::Santa, (52.0, h), 500.0);
        let mut peaks = 0;
        let mut previous = 0.0;
        for i in 0..=660 {
            let p = rig.pose(i as f32 / 660.0);
            assert!((p.body_y + h * p.body_scale - h).abs() < 0.001);
            assert!(p.bar_y >= rig.high && p.bar_y <= rig.low);
            if p.lift > 0.99 && previous <= 0.99 {
                peaks += 1;
            }
            previous = p.lift;
        }
        assert_eq!(peaks, 3);
        assert_eq!(rig.pose(1.0).face, 2);
        assert!((rig.pose(1.0).bar_y - rig.low).abs() < 0.001);
    }
}
