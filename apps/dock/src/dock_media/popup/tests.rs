use super::Layout;
use muelle_config::PlayerStyle;
use muelle_core::frame::DockEdge;
use windows::Win32::Foundation::RECT;

#[test]
fn bottom_dock_popup_anchors_above_card_and_expands_upward_for_library() {
    let screen = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let anchor = RECT {
        left: 1100,
        top: 1016,
        right: 1320,
        bottom: 1064,
    };
    let closed = Layout::compute(
        anchor,
        screen,
        DockEdge::Bottom,
        1.0,
        PlayerStyle::Card,
        false,
        false,
        true,
    );
    let open = Layout::compute(
        anchor,
        screen,
        DockEdge::Bottom,
        1.0,
        PlayerStyle::Card,
        false,
        true,
        true,
    );
    // Bottom edge stays anchored right above the Dock card while library opens upward.
    assert_eq!(closed.bounds.bottom, open.bounds.bottom);
    assert!(open.bounds.top < closed.bounds.top);
    assert!(open.bounds.top >= screen.top);
    assert!(closed.volume_span.is_none());
}

#[test]
fn classic_style_attaches_volume_capsule_beside_player() {
    let screen = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let anchor = RECT {
        left: 800,
        top: 1016,
        right: 1020,
        bottom: 1064,
    };
    let with_vol = Layout::compute(
        anchor,
        screen,
        DockEdge::Bottom,
        1.0,
        PlayerStyle::Classic,
        false,
        false,
        true,
    );
    let no_vol = Layout::compute(
        anchor,
        screen,
        DockEdge::Bottom,
        1.0,
        PlayerStyle::Classic,
        false,
        false,
        false,
    );
    assert!(with_vol.volume_span.is_some());
    assert!(no_vol.volume_span.is_none());
    assert!(
        with_vol.bounds.right - with_vol.bounds.left > no_vol.bounds.right - no_vol.bounds.left
    );
}

#[test]
fn side_dock_popup_stays_inside_screen_on_left_and_right_edges() {
    let screen = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let left_anchor = RECT {
        left: 8,
        top: 500,
        right: 56,
        bottom: 580,
    };
    let left = Layout::compute(
        left_anchor,
        screen,
        DockEdge::Left,
        1.0,
        PlayerStyle::Card,
        false,
        false,
        true,
    );
    assert!(left.bounds.left + left.player_top as i32 >= left_anchor.right);

    let right_anchor = RECT {
        left: 1864,
        top: 500,
        right: 1912,
        bottom: 580,
    };
    let right = Layout::compute(
        right_anchor,
        screen,
        DockEdge::Right,
        1.0,
        PlayerStyle::Card,
        false,
        false,
        true,
    );
    assert!(right.bounds.right - right.player_top as i32 <= right_anchor.left);
}
