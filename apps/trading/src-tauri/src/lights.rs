//! What the pad's lights say about the desk. Pure: desk state in, one light frame out.
//!
//! - Safe (not armed): all keys dim amber.
//! - Armed: each key glows its action colour (buy green, sell red); the flatten key shows the
//!   position: white when flat, green when long, red when short.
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
    let colors = i.keymap.map(|a| match a {
        Action::Buy => GREEN,
        Action::Sell => RED,
        Action::Flatten => flat_color,
    });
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
        }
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
