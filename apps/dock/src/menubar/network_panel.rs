//! The network menu under the network icon, as macOS shows its Wi-Fi menu:
//! what the computer is connected through, its Wi-Fi networks and Windows'
//! network settings.
//!
//! *Other Networks…* turns the menu into the list of Wi-Fi networks, laid
//! out as Windows' own list: Wi-Fi and its switch, the connected network with
//! *Disconnect*, the other networks in range, then Windows' Wi-Fi settings.

use anyhow::Result;
use muelle_shell::{
    status::Network,
    wifi::{Power, Snapshot as Wifi, WifiNetwork},
};
use windows::{UI::Composition::VisualCollection, core::Interface};

use crate::{gfx::Gfx, strings};

use super::{
    IslandAction, Look, MenuBar, Span, glyph,
    island::IslandGeometry,
    paint::{add_rounded_box, add_visual, rgba},
};

/// Width of the menu, in pixels at 96 DPI.
const WIDTH: f32 = 280.0;
/// Space above the title and below the last row.
const PAD_TOP: f32 = 10.0;
const PAD_BOTTOM: f32 = 8.0;
const TITLE_ROW: f32 = 26.0;
/// The current connection: its icon, name and state.
const CONNECTION_ROW: f32 = 44.0;
const SEPARATOR_ROW: f32 = 9.0;
const ACTION_ROW: f32 = 28.0;
const INSET: f32 = 14.0;

/// The Wi-Fi list's rows.
const HEADER_ROW: f32 = 34.0;
const NETWORK_ROW: f32 = 40.0;
/// Under the connected network, the row of its *Disconnect* button.
const DISCONNECT_ROW: f32 = 34.0;
const MESSAGE_ROW: f32 = 40.0;
/// Networks shown at most, the connected one included.
const MAX_NETWORKS: usize = 7;
/// The Wi-Fi switch.
const SWITCH_WIDTH: f32 = 36.0;
const SWITCH_HEIGHT: f32 = 20.0;
const SWITCH_KNOB: f32 = 14.0;

const BACK: char = '\u{E72B}';
const LOCK: char = '\u{E72E}';
const INFO: char = '\u{E946}';
/// How large the lock is on the Wi-Fi icon, as Windows' list draws it.
const LOCK_SCALE: f32 = 0.6;
const REFRESH: char = '\u{E72C}';

/// The switch's colour when on.
fn accent() -> windows::UI::Color {
    rgba(37, 99, 235, 255)
}

/// Whether `network` is a connection to show a row for.
fn connected(network: Network) -> bool {
    matches!(network, Network::Wifi { .. } | Network::Ethernet)
}

/// The menu's height, in pixels at 96 DPI.
pub(super) fn network_panel_height(network: Network) -> f32 {
    PAD_TOP
        + TITLE_ROW
        + if connected(network) {
            CONNECTION_ROW
        } else {
            0.0
        }
        + SEPARATOR_ROW
        + 2.0 * ACTION_ROW
        + PAD_BOTTOM
}

/// What the Wi-Fi list shows between its header and its footer.
enum Body<'a> {
    Networks(&'a [WifiNetwork]),
    /// A line of text, and the action of a row under it.
    Message(&'static str, Option<(&'static str, IslandAction)>),
}

fn body(wifi: &Wifi) -> Body<'_> {
    let text = strings::text();
    match wifi.power {
        Power::Missing => Body::Message(text.wifi_missing, None),
        Power::Off => Body::Message(text.wifi_off, None),
        Power::Unknown => Body::Message(text.wifi_searching, None),
        Power::On if wifi.denied => Body::Message(
            text.wifi_location,
            Some((text.wifi_location_settings, IslandAction::LocationSettings)),
        ),
        Power::On if wifi.networks.is_empty() => Body::Message(
            if wifi.scanning {
                text.wifi_searching
            } else {
                text.wifi_none
            },
            None,
        ),
        Power::On => Body::Networks(&wifi.networks[..wifi.networks.len().min(MAX_NETWORKS)]),
    }
}

fn network_height(network: &WifiNetwork) -> f32 {
    NETWORK_ROW
        + if network.connected {
            DISCONNECT_ROW
        } else {
            0.0
        }
}

/// The Wi-Fi list's height, in pixels at 96 DPI.
pub(super) fn wifi_list_height(wifi: &Wifi) -> f32 {
    let body = match body(wifi) {
        Body::Networks(networks) => networks.iter().map(network_height).sum(),
        Body::Message(_, action) => MESSAGE_ROW + if action.is_some() { ACTION_ROW } else { 0.0 },
    };
    PAD_TOP + HEADER_ROW + SEPARATOR_ROW + body + SEPARATOR_ROW + ACTION_ROW + PAD_BOTTOM
}

/// Where the menu hangs: centred under the icon at `center`, inside the bar
/// of `width` physical pixels.
pub(super) fn network_span_under(center: f32, width: f32, scale: f32) -> Span {
    let px = |value: f32| (value * scale).round();
    let menu = px(WIDTH);
    let margin = px(8.0);
    let left = (center - menu / 2.0)
        .round()
        .clamp(margin, (width - margin - menu).max(margin));
    Span {
        left,
        right: left + menu,
    }
}

fn title(network: Network) -> &'static str {
    let text = strings::text();
    match network {
        Network::Wifi { .. } => text.network_wifi,
        Network::Ethernet => text.network_ethernet,
        Network::Airplane => text.network_airplane,
        Network::Offline => text.network_offline,
    }
}

impl MenuBar {
    pub(super) fn draw_network_panel(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        look: &Look,
    ) -> Result<()> {
        match &look.wifi {
            Some(wifi) => self.draw_wifi_list(gfx, layers, geometry, wifi),
            None => self.draw_network_menu(gfx, layers, geometry, look.status.network),
        }
    }

    fn draw_network_menu(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        network: Network,
    ) -> Result<()> {
        let px = |v| geometry.px(v);
        let c = &gfx.compositor;
        let ink = geometry.ink();
        let text = strings::text();
        let room = geometry.width - px(2.0 * INSET);
        let mut y = px(PAD_TOP);

        let label = gfx.text_brush_fitted(title(network), geometry.scale, 13.0, true, ink, room)?;
        add_visual(
            c,
            layers,
            &label.brush.cast()?,
            px(INSET),
            y + (px(TITLE_ROW) - label.height) / 2.0,
            label.width,
            label.height,
        )?;
        y += px(TITLE_ROW);

        if connected(network) {
            let icon = match network {
                Network::Wifi { bars, has_internet } => {
                    gfx.wifi_brush(bars, has_internet, geometry.scale, ink)?
                }
                _ => gfx.glyph_brush(&[(glyph::ETHERNET, 1.0)], geometry.scale, ink)?,
            };
            let disc = px(28.0);
            let row = px(CONNECTION_ROW);
            add_rounded_box(
                c,
                layers,
                px(INSET),
                y + (row - disc) / 2.0,
                disc,
                disc,
                disc / 2.0,
                geometry.control_fill(),
                None,
            )?;
            add_visual(
                c,
                layers,
                &icon.brush.cast()?,
                px(INSET) + (disc - icon.width) / 2.0,
                y + (row - icon.height) / 2.0,
                icon.width,
                icon.height,
            )?;
            let left = px(INSET) + disc + px(10.0);
            let width = geometry.width - left - px(INSET);
            let name = self.network_name.as_deref().unwrap_or(title(network));
            let name = gfx.text_brush_fitted(name, geometry.scale, 12.5, false, ink, width)?;
            let internet = !matches!(
                network,
                Network::Wifi {
                    has_internet: false,
                    ..
                }
            );
            let state = gfx.text_brush_fitted(
                if internet {
                    text.network_connected
                } else {
                    text.network_no_internet
                },
                geometry.scale,
                10.5,
                false,
                ink,
                width,
            )?;
            let lines = name.height + state.height;
            let top = y + (row - lines) / 2.0;
            add_visual(
                c,
                layers,
                &name.brush.cast()?,
                left,
                top,
                name.width,
                name.height,
            )?;
            add_visual(
                c,
                layers,
                &state.brush.cast()?,
                left,
                top + name.height,
                state.width,
                state.height,
            )?
            .SetOpacity(0.6)?;
            y += row;
        }

        self.separator(gfx, layers, geometry, y)?;
        y += px(SEPARATOR_ROW);

        for (label, action) in [
            (text.network_other, IslandAction::NetworkList),
            (text.network_settings, IslandAction::NetworkSettings),
        ] {
            self.action_row(gfx, layers, geometry, y, label, action)?;
            y += px(ACTION_ROW);
        }
        Ok(())
    }

    fn draw_wifi_list(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        wifi: &Wifi,
    ) -> Result<()> {
        let px = |v| geometry.px(v);
        let c = &gfx.compositor;
        let ink = geometry.ink();
        let text = strings::text();
        let mut y = px(PAD_TOP);

        // Back, "Wi-Fi" and its switch.
        let row = px(HEADER_ROW);
        let back = gfx.glyph_brush(&[(BACK, 1.0)], geometry.scale, ink)?;
        add_visual(
            c,
            layers,
            &back.brush.cast()?,
            px(INSET) - px(2.0),
            y + (row - back.height) / 2.0,
            back.width,
            back.height,
        )?
        .SetOpacity(0.85)?;
        self.island_hits.push(geometry.hit(
            px(4.0),
            y,
            px(INSET) + back.width,
            row,
            IslandAction::NetworkBack,
        ));
        let label_left = px(INSET) + back.width + px(8.0);
        let label = gfx.text_brush_fitted(
            text.network_wifi,
            geometry.scale,
            13.0,
            true,
            ink,
            geometry.width - label_left - px(INSET + SWITCH_WIDTH + 8.0),
        )?;
        add_visual(
            c,
            layers,
            &label.brush.cast()?,
            label_left,
            y + (row - label.height) / 2.0,
            label.width,
            label.height,
        )?;
        if wifi.power != Power::Missing {
            let x = geometry.width - px(INSET + SWITCH_WIDTH);
            self.switch(
                gfx,
                layers,
                geometry,
                x,
                y + (row - px(SWITCH_HEIGHT)) / 2.0,
                wifi.power == Power::On,
            )?;
            self.island_hits.push(geometry.hit(
                x - px(6.0),
                y,
                px(SWITCH_WIDTH + 12.0),
                row,
                IslandAction::WifiPower,
            ));
        }
        y += row;
        self.separator(gfx, layers, geometry, y)?;
        y += px(SEPARATOR_ROW);

        match body(wifi) {
            Body::Networks(networks) => {
                for (index, network) in networks.iter().enumerate() {
                    let connecting = wifi.connecting.as_deref() == Some(network.ssid.as_str());
                    self.network_row(gfx, layers, geometry, y, index, network, connecting)?;
                    y += px(network_height(network));
                }
            }
            Body::Message(message, action) => {
                let line = gfx.text_brush_fitted(
                    message,
                    geometry.scale,
                    12.0,
                    false,
                    ink,
                    geometry.width - px(2.0 * INSET),
                )?;
                add_visual(
                    c,
                    layers,
                    &line.brush.cast()?,
                    px(INSET),
                    y + (px(MESSAGE_ROW) - line.height) / 2.0,
                    line.width,
                    line.height,
                )?
                .SetOpacity(0.6)?;
                y += px(MESSAGE_ROW);
                if let Some((label, action)) = action {
                    self.action_row(gfx, layers, geometry, y, label, action)?;
                    y += px(ACTION_ROW);
                }
            }
        }

        self.separator(gfx, layers, geometry, y)?;
        y += px(SEPARATOR_ROW);
        // Windows' Wi-Fi settings, and scanning again.
        let row = px(ACTION_ROW);
        let refresh = gfx.glyph_brush(&[(REFRESH, 1.0)], geometry.scale, ink)?;
        let refresh_left = geometry.width - px(INSET) - refresh.width;
        let label = gfx.text_brush_fitted(
            text.wifi_more_settings,
            geometry.scale,
            12.5,
            false,
            ink,
            refresh_left - px(INSET + 8.0),
        )?;
        add_visual(
            c,
            layers,
            &label.brush.cast()?,
            px(INSET),
            y + (row - label.height) / 2.0,
            label.width,
            label.height,
        )?
        .SetOpacity(0.88)?;
        self.island_hits.push(geometry.hit(
            px(6.0),
            y,
            refresh_left - px(12.0),
            row,
            IslandAction::WifiSettings,
        ));
        if wifi.power == Power::On {
            add_visual(
                c,
                layers,
                &refresh.brush.cast()?,
                refresh_left,
                y + (row - refresh.height) / 2.0,
                refresh.width,
                refresh.height,
            )?
            .SetOpacity(if wifi.scanning { 0.35 } else { 0.8 })?;
            self.island_hits.push(geometry.hit(
                refresh_left - px(6.0),
                y,
                refresh.width + px(12.0),
                row,
                IslandAction::WifiRefresh,
            ));
        }
        Ok(())
    }

    /// A network in the Wi-Fi list; the connected one with its *Disconnect*
    /// button under it.
    #[allow(clippy::too_many_arguments)]
    fn network_row(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        y: f32,
        index: usize,
        network: &WifiNetwork,
        connecting: bool,
    ) -> Result<()> {
        let px = |v| geometry.px(v);
        let c = &gfx.compositor;
        let ink = geometry.ink();
        let text = strings::text();
        let row = px(NETWORK_ROW);
        if network.connected {
            let block = px(network_height(network)) - px(2.0);
            add_rounded_box(
                c,
                layers,
                px(6.0),
                y,
                geometry.width - px(12.0),
                block,
                px(8.0),
                geometry.control_fill(),
                None,
            )?;
            // The accent bar Windows' list marks the connected network with.
            add_rounded_box(
                c,
                layers,
                px(6.0),
                y + px(10.0),
                px(3.0),
                block - px(20.0),
                px(1.5),
                accent(),
                None,
            )?;
        }
        let icon = gfx.wifi_brush(network.bars(), true, geometry.scale, ink)?;
        add_visual(
            c,
            layers,
            &icon.brush.cast()?,
            px(INSET),
            y + (row - icon.height) / 2.0,
            icon.width,
            icon.height,
        )?;
        if network.secured {
            // Over the icon's lower right corner.
            let lock = gfx.glyph_brush(&[(LOCK, 1.0)], geometry.scale, ink)?;
            let (width, height) = (lock.width * LOCK_SCALE, lock.height * LOCK_SCALE);
            add_visual(
                c,
                layers,
                &lock.brush.cast()?,
                px(INSET) + icon.width - width * 0.55,
                y + (row + icon.height) / 2.0 - height * 0.85,
                width,
                height,
            )?;
        }
        let left = px(INSET) + icon.width + px(10.0);
        let info_room = if network.connected { px(28.0) } else { 0.0 };
        let width = geometry.width - left - px(INSET) - info_room;
        let name = gfx.text_brush_fitted(&network.ssid, geometry.scale, 12.5, false, ink, width)?;
        let state = if connecting {
            Some(text.wifi_connecting)
        } else if network.connected && network.secured {
            Some(text.wifi_connected_secured)
        } else if network.connected {
            Some(text.network_connected)
        } else {
            None
        };
        let state = state
            .map(|state| gfx.text_brush_fitted(state, geometry.scale, 10.5, false, ink, width))
            .transpose()?;
        let lines = name.height + state.as_ref().map_or(0.0, |state| state.height);
        let top = y + (row - lines) / 2.0;
        add_visual(
            c,
            layers,
            &name.brush.cast()?,
            left,
            top,
            name.width,
            name.height,
        )?;
        if let Some(state) = state {
            add_visual(
                c,
                layers,
                &state.brush.cast()?,
                left,
                top + name.height,
                state.width,
                state.height,
            )?
            .SetOpacity(0.6)?;
        }
        if !network.connected {
            self.island_hits.push(geometry.hit(
                px(6.0),
                y,
                geometry.width - px(12.0),
                row,
                IslandAction::WifiConnect(index),
            ));
            return Ok(());
        }
        // Its details, in Windows' Wi-Fi settings.
        let info = gfx.glyph_brush(&[(INFO, 1.0)], geometry.scale, ink)?;
        let info_left = geometry.width - px(INSET) - info.width;
        add_visual(
            c,
            layers,
            &info.brush.cast()?,
            info_left,
            y + (row - info.height) / 2.0,
            info.width,
            info.height,
        )?
        .SetOpacity(0.75)?;
        self.island_hits.push(geometry.hit(
            info_left - px(6.0),
            y,
            info.width + px(12.0),
            row,
            IslandAction::WifiSettings,
        ));
        // Disconnect, at the right under the name.
        let label = gfx.text_brush_fitted(
            text.wifi_disconnect,
            geometry.scale,
            12.0,
            false,
            ink,
            geometry.width - px(4.0 * INSET),
        )?;
        let button_width = (label.width + px(28.0)).max((geometry.width * 0.45).round());
        let button_height = px(24.0);
        let x = geometry.width - px(INSET) - button_width;
        let button_y = y + row + (px(DISCONNECT_ROW) - px(2.0) - button_height) / 2.0;
        add_rounded_box(
            c,
            layers,
            x,
            button_y,
            button_width,
            button_height,
            px(6.0),
            geometry.control_fill(),
            Some(geometry.border()),
        )?;
        add_visual(
            c,
            layers,
            &label.brush.cast()?,
            x + (button_width - label.width) / 2.0,
            button_y + (button_height - label.height) / 2.0,
            label.width,
            label.height,
        )?;
        self.island_hits.push(geometry.hit(
            x,
            button_y,
            button_width,
            button_height,
            IslandAction::WifiDisconnect,
        ));
        Ok(())
    }

    /// The Wi-Fi switch, its knob at the right when on.
    fn switch(
        &self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        x: f32,
        y: f32,
        on: bool,
    ) -> Result<()> {
        let px = |v| geometry.px(v);
        let c = &gfx.compositor;
        let (width, height, knob) = (px(SWITCH_WIDTH), px(SWITCH_HEIGHT), px(SWITCH_KNOB));
        let (fill, border, knob_fill) = if on {
            (accent(), None, rgba(255, 255, 255, 255))
        } else if geometry.light {
            (
                geometry.control_fill(),
                Some(rgba(0, 0, 0, 110)),
                rgba(0, 0, 0, 150),
            )
        } else {
            (
                geometry.control_fill(),
                Some(rgba(255, 255, 255, 120)),
                rgba(255, 255, 255, 190),
            )
        };
        add_rounded_box(c, layers, x, y, width, height, height / 2.0, fill, border)?;
        let inset = (height - knob) / 2.0;
        let knob_x = if on {
            x + width - inset - knob
        } else {
            x + inset
        };
        add_rounded_box(
            c,
            layers,
            knob_x,
            y + inset,
            knob,
            knob,
            knob / 2.0,
            knob_fill,
            None,
        )
    }

    fn separator(
        &self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        y: f32,
    ) -> Result<()> {
        let px = |v| geometry.px(v);
        add_rounded_box(
            &gfx.compositor,
            layers,
            px(INSET),
            y + (px(SEPARATOR_ROW) - px(1.0)) / 2.0,
            geometry.width - px(2.0 * INSET),
            px(1.0).max(1.0),
            0.0,
            geometry.border(),
            None,
        )
    }

    fn action_row(
        &mut self,
        gfx: &Gfx,
        layers: &VisualCollection,
        geometry: IslandGeometry,
        y: f32,
        label: &str,
        action: IslandAction,
    ) -> Result<()> {
        let px = |v| geometry.px(v);
        let row = px(ACTION_ROW);
        let label = gfx.text_brush_fitted(
            label,
            geometry.scale,
            12.5,
            false,
            geometry.ink(),
            geometry.width - px(2.0 * INSET),
        )?;
        add_visual(
            &gfx.compositor,
            layers,
            &label.brush.cast()?,
            px(INSET),
            y + (row - label.height) / 2.0,
            label.width,
            label.height,
        )?
        .SetOpacity(0.88)?;
        self.island_hits
            .push(geometry.hit(px(6.0), y, geometry.width - px(12.0), row, action));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_network_menu_shows_a_connection_row_only_when_connected() {
        let wifi = network_panel_height(Network::Wifi {
            bars: 3,
            has_internet: true,
        });
        assert_eq!(wifi, network_panel_height(Network::Ethernet));
        assert_eq!(
            wifi - CONNECTION_ROW,
            network_panel_height(Network::Offline)
        );
        assert_eq!(
            network_panel_height(Network::Offline),
            network_panel_height(Network::Airplane)
        );
    }

    #[test]
    fn the_network_menu_hangs_under_its_icon_inside_the_bar() {
        // Centred under an icon in the middle of the bar.
        let span = network_span_under(1000.0, 3840.0, 1.0);
        assert_eq!((span.left, span.right), (860.0, 1140.0));
        // Near the right edge, it stays 8 pixels inside.
        let span = network_span_under(3830.0, 3840.0, 1.0);
        assert_eq!(span.right, 3832.0);
        // At 175%, everything scales.
        let span = network_span_under(3000.0, 3840.0, 1.75);
        assert_eq!(span.width(), (WIDTH * 1.75).round());
    }

    #[test]
    fn the_wifi_list_grows_with_its_networks_and_the_disconnect_row() {
        let empty = Wifi {
            power: Power::On,
            ..Wifi::default()
        };
        let base = wifi_list_height(&Wifi {
            power: Power::Off,
            ..Wifi::default()
        });
        // No networks yet: one line of text, as when Wi-Fi is off.
        assert_eq!(wifi_list_height(&empty), base);
        let denied = Wifi {
            denied: true,
            ..empty.clone()
        };
        assert_eq!(wifi_list_height(&denied), base + ACTION_ROW);
    }
}
