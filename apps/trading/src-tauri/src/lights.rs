//! What the pad's lights say about the desk. Pure: desk state in, one light frame out.
//!
//! - Safe (not armed): all keys dim amber.
//! - Armed: each key glows its own colour if one was chosen, otherwise its action colour (buy
//!   green, sell red); a flatten key without a chosen colour shows the position: white when
//!   flat, green when long, red when short.
//! - An order in flight: breathing. A fill: one bright flash. A rejection: fast red blink.
//! - Armed but the price feed is stale: lights off (nothing should be pressed now).

use clicker::ipc::{LightFrame, LightPattern};
use clicker::model::Rgb;
use rust_decimal::Decimal;

use crate::actions::Action;

pub const AMBER: Rgb = Rgb::new(255, 140, 0);
pub const GREEN: Rgb = Rgb::new(0, 255, 70);
pub const RED: Rgb = Rgb::new(255, 25, 15);
pub const WHITE: Rgb = Rgb::new(230, 230, 230);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blip {
    Fill,
    Reject,
}

#[derive(Debug, Clone)]
pub struct LightInputs {
    pub armed: bool,
    pub position_qty: Decimal,
    pub pending: bool,
    pub stale: bool,
    pub blip: Option<Blip>,
    pub keymap: [Action; 3],
    /// Colours chosen per physical key; `None` uses the action's colour.
    pub custom: [Option<Rgb>; 3],
}

/// "#rrggbb" -> colour (None for anything else).
pub fn parse_color(s: Option<&str>) -> Option<Rgb> {
    s.and_then(Rgb::parse_hex)
}

pub fn frame(i: &LightInputs) -> LightFrame {
    if !i.armed {
        return LightFrame {
            colors: [AMBER.scaled(22); 3],
            pattern: LightPattern::Solid,
        };
    }
    if i.blip == Some(Blip::Reject) {
        return LightFrame {
            colors: [RED; 3],
            pattern: LightPattern::Blink,
        };
    }
    if i.stale {
        return LightFrame::off();
    }
    let flat_color = if i.position_qty > Decimal::ZERO {
        GREEN
    } else if i.position_qty < Decimal::ZERO {
        RED
    } else {
        WHITE.scaled(45)
    };
    let mut colors = i.keymap.map(|a| match a {
        Action::Buy => GREEN,
        Action::Sell => RED,
        Action::Flatten => flat_color,
    });
    for (c, custom) in colors.iter_mut().zip(i.custom) {
        if let Some(rgb) = custom {
            *c = rgb;
        }
    }
    let pattern = if i.blip == Some(Blip::Fill) {
        LightPattern::Flash
    } else if i.pending {
        LightPattern::Pulse
    } else {
        LightPattern::Solid
    };
    LightFrame { colors, pattern }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn base() -> LightInputs {
        LightInputs {
            armed: true,
            position_qty: dec!(0),
            pending: false,
            stale: false,
            blip: None,
            keymap: [Action::Buy, Action::Sell, Action::Flatten],
            custom: [None; 3],
        }
    }

    #[test]
    fn chosen_colours_win_when_armed_but_not_when_safe() {
        let blue = Rgb::new(0, 80, 255);
        let f = frame(&LightInputs {
            custom: [None, Some(blue), None],
            ..base()
        });
        assert_eq!(f.colors, [GREEN, blue, WHITE.scaled(45)]);
        let safe = frame(&LightInputs {
            armed: false,
            custom: [Some(blue); 3],
            ..base()
        });
        assert!(safe.colors.iter().all(|c| *c == AMBER.scaled(22)));
        assert_eq!(parse_color(Some("#0050ff")), Some(blue));
        assert_eq!(parse_color(Some("nope")), None);
    }

    #[test]
    fn safe_is_dim_amber() {
        let f = frame(&LightInputs {
            armed: false,
            ..base()
        });
        assert_eq!(f.pattern, LightPattern::Solid);
        assert!(f.colors.iter().all(|c| *c == AMBER.scaled(22)));
    }

    #[test]
    fn armed_colours_follow_the_keymap_and_position() {
        let f = frame(&base());
        assert_eq!(f.colors, [GREEN, RED, WHITE.scaled(45)]);
        assert_eq!(
            frame(&LightInputs {
                position_qty: dec!(5),
                ..base()
            })
            .colors[2],
            GREEN
        );
        assert_eq!(
            frame(&LightInputs {
                position_qty: dec!(-5),
                ..base()
            })
            .colors[2],
            RED
        );
        let swapped = frame(&LightInputs {
            keymap: [Action::Flatten, Action::Sell, Action::Buy],
            ..base()
        });
        assert_eq!(swapped.colors, [WHITE.scaled(45), RED, GREEN]);
    }

    #[test]
    fn events_change_the_pattern() {
        assert_eq!(
            frame(&LightInputs {
                pending: true,
                ..base()
            })
            .pattern,
            LightPattern::Pulse
        );
        assert_eq!(
            frame(&LightInputs {
                blip: Some(Blip::Fill),
                ..base()
            })
            .pattern,
            LightPattern::Flash
        );
        let r = frame(&LightInputs {
            blip: Some(Blip::Reject),
            ..base()
        });
        assert_eq!((r.pattern, r.colors), (LightPattern::Blink, [RED; 3]));
        assert_eq!(
            frame(&LightInputs {
                stale: true,
                ..base()
            })
            .pattern,
            LightPattern::Off
        );
    }
}
