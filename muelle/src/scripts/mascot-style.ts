import { STYLE_PREVIEWS, STYLE_TIMELINE } from "../../../apps/settings/src/mascot-style";
import { MASCOT_FRAME_COUNT } from "../../../apps/settings/src/mascots";
import { watchVisible } from "@/scripts/crab";
import { prefersReducedMotion } from "@/lib/motion";

type Name = keyof typeof STYLE_PREVIEWS;
type Key = readonly [number, number, readonly [number, number, number, number]];

/** The act, then a rest, so the row is calm most of the time. */
const PERIOD = 9000;
/** Each mascot starts a moment after the one before, as a wave. */
const STAGGER = 260;
/** The pose the row shows at rest (happy), as in the static sprites. */
const REST = 2;
const SHARE = STYLE_TIMELINE.duration / PERIOD;
const HOLD = "steps(1, end)";

const pose = (index: number) => `${(index / (MASCOT_FRAME_COUNT - 1)) * 100}% 0`;

/**
 * The Dock's keys as Web Animations keyframes, the act squeezed into the
 * period's first share. The compositor eases into a key; the browser eases
 * out of one, so each key takes the next one's curve.
 */
function keyframes(
  keys: readonly Key[],
  value: (v: number) => Keyframe,
  stepped = false,
): Keyframe[] {
  const frames = keys.map(([t, v], i): Keyframe => {
    const next = keys[i + 1];
    const easing = stepped ? HOLD : next ? `cubic-bezier(${next[2].join(", ")})` : "linear";
    return { offset: t * SHARE, easing, ...value(v) };
  });
  const last = keys[keys.length - 1][1];
  return [...frames, { offset: 1, ...value(last) }];
}

/**
 * The mascots to pick from put on their sunglasses, one after another, with
 * the same art and timeline as the Dock (`groove.rs`). Browser-owned
 * animations, played only while the row is on screen.
 */
export function initMascotStyle(root: HTMLElement) {
  const picks = [...root.querySelectorAll<HTMLElement>("[data-style]")];
  if (!picks.length || typeof picks[0].animate !== "function" || prefersReducedMotion()) return;
  const animations: Animation[] = [];
  picks.forEach((pick, index) => {
    const name = pick.dataset.style as Name;
    const preview = STYLE_PREVIEWS[name];
    const stage = pick.querySelector<HTMLElement>("[data-style-stage]");
    const face = pick.querySelector<HTMLElement>("[data-style-face]");
    const prop = pick.querySelector<HTMLElement>("[data-style-prop]");
    if (!preview || !stage || !face || !prop) return;
    const cell = Number(pick.dataset.cell) || 1;
    // Whole cells of lift, as the Dock rounds them to whole pixels.
    const lift = (cells: number) => (cells === 0 ? 0 : Math.max(1, Math.round(cells * cell)));
    const timing: KeyframeAnimationOptions = {
      duration: PERIOD,
      delay: index * STAGGER,
      iterations: Infinity,
      fill: "both",
    };
    const tilt = preview.sways ? STYLE_TIMELINE.sway : STYLE_TIMELINE.nod;
    const worn = keyframes(
      STYLE_TIMELINE.worn,
      (v) => ({ backgroundPosition: pose(v ? preview.face : 0) }),
      true,
    );
    // Back to the row's resting pose once the act is over.
    worn.splice(
      -1,
      1,
      { offset: SHARE, easing: HOLD, backgroundPosition: pose(REST) },
      { offset: 1, backgroundPosition: pose(REST) },
    );
    animations.push(
      stage.animate(
        keyframes(tilt, (v) => ({ transform: `rotate(${v}deg)` })),
        timing,
      ),
      prop.animate(
        keyframes(STYLE_TIMELINE.drop, (v) => ({ transform: `translateY(${-lift(v)}px)` })),
        timing,
      ),
      prop.animate(
        keyframes(STYLE_TIMELINE.fade, (v) => ({ opacity: v })),
        timing,
      ),
      prop.animate(
        keyframes(
          STYLE_TIMELINE.shine,
          (v) => ({ backgroundPosition: v ? "100% 0" : "0% 0" }),
          true,
        ),
        timing,
      ),
      face.animate(worn, timing),
    );
  });
  let visible = false;
  const update = () => {
    for (const animation of animations) {
      if (visible && !document.hidden) animation.play();
      else animation.pause();
    }
  };
  update();
  watchVisible(picks[0].parentElement ?? picks[0], (seen) => {
    visible = seen;
    update();
  });
  document.addEventListener("visibilitychange", update);
}
