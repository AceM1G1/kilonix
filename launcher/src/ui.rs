//! Kilonix look & feel: colors and custom widget styles.
use iced::widget::{button, container, progress_bar};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

pub fn slate() -> Color { Color::from_rgb8(0x16, 0x19, 0x20) }
pub fn slate_hi() -> Color { Color::from_rgb8(0x1E, 0x23, 0x2D) }
pub fn edge() -> Color { Color::from_rgb8(0x27, 0x2D, 0x39) }
pub fn deep() -> Color { Color::from_rgb8(0x0F, 0x11, 0x16) }
pub fn cyan() -> Color { Color::from_rgb8(0x00, 0xE5, 0xFF) }
pub fn amber() -> Color { Color::from_rgb8(0xFF, 0xB3, 0x00) }
pub fn red() -> Color { Color::from_rgb8(0xFF, 0x52, 0x52) }
pub fn dim() -> Color { Color::from_rgb8(0x8A, 0x90, 0x9A) }
pub fn light() -> Color { Color::from_rgb8(0xE6, 0xE8, 0xEB) }

fn border(color: Color, width: f32, radius: f32) -> Border {
    Border { color, width, radius: radius.into() }
}

fn glow(color: Color, alpha: f32, blur: f32) -> Shadow {
    Shadow {
        color: Color { a: alpha, ..color },
        offset: Vector::new(0.0, 0.0),
        blur_radius: blur,
    }
}

// ---------- containers ----------

pub fn panel(_t: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(slate())),
        border: border(edge(), 1.0, 14.0),
        ..container::Style::default()
    }
}

pub fn inset(_t: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(deep())),
        border: border(edge(), 1.0, 10.0),
        ..container::Style::default()
    }
}

pub fn pill(c: Color) -> impl Fn(&Theme) -> container::Style {
    move |_t: &Theme| container::Style {
        background: Some(Background::Color(c)),
        text_color: Some(Color::WHITE),
        border: border(Color::TRANSPARENT, 0.0, 20.0),
        ..container::Style::default()
    }
}

// ---------- progress bar ----------

pub fn bar(color: Color) -> impl Fn(&Theme) -> progress_bar::Style {
    move |_t: &Theme| progress_bar::Style {
        background: Background::Color(edge()),
        bar: Background::Color(color),
        border: border(Color::TRANSPARENT, 0.0, 3.0),
    }
}

// ---------- buttons ----------

fn hovered(s: button::Status) -> bool {
    matches!(s, button::Status::Hovered | button::Status::Pressed)
}

pub fn card_btn(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_t: &Theme, status: button::Status| {
        let h = hovered(status);
        button::Style {
            background: Some(Background::Color(if h { slate_hi() } else { slate() })),
            text_color: light(),
            border: border(if selected || h { cyan() } else { edge() }, if selected { 2.0 } else { 1.0 }, 12.0),
            shadow: if h || selected { glow(cyan(), 0.30, 16.0) } else { Shadow::default() },
        }
    }
}

pub fn primary_btn(_t: &Theme, status: button::Status) -> button::Style {
    let (bg, text) = match status {
        button::Status::Hovered | button::Status::Pressed => (Color::from_rgb8(0x5C, 0xF0, 0xFF), deep()),
        button::Status::Disabled => (edge(), dim()),
        _ => (cyan(), deep()),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: text,
        border: border(Color::TRANSPARENT, 0.0, 10.0),
        shadow: if hovered(status) { glow(cyan(), 0.45, 18.0) } else { Shadow::default() },
    }
}

pub fn ghost_btn(_t: &Theme, status: button::Status) -> button::Style {
    let h = hovered(status);
    let disabled = matches!(status, button::Status::Disabled);
    button::Style {
        background: if h { Some(Background::Color(slate_hi())) } else { None },
        text_color: if disabled { dim() } else { light() },
        border: border(if h { cyan() } else { edge() }, 1.0, 10.0),
        shadow: Shadow::default(),
    }
}

pub fn danger_btn(_t: &Theme, status: button::Status) -> button::Style {
    let h = hovered(status);
    let disabled = matches!(status, button::Status::Disabled);
    let c = if disabled { dim() } else { red() };
    button::Style {
        background: if h { Some(Background::Color(Color { a: 0.15, ..red() })) } else { None },
        text_color: c,
        border: border(if disabled { edge() } else { red() }, 1.0, 10.0),
        shadow: Shadow::default(),
    }
}

pub fn tab_btn(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_t: &Theme, status: button::Status| {
        let h = hovered(status);
        button::Style {
            background: if active || h { Some(Background::Color(slate())) } else { None },
            text_color: if active { cyan() } else if h { light() } else { dim() },
            border: border(if active { cyan() } else { Color::TRANSPARENT }, 1.0, 10.0),
            shadow: Shadow::default(),
        }
    }
}

pub fn violet() -> Color { Color::from_rgb8(0xB3, 0x88, 0xFF) }

pub fn warn_panel(_t: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(slate())),
        border: border(amber(), 1.5, 14.0),
        ..container::Style::default()
    }
}

pub fn amber_btn(_t: &Theme, status: button::Status) -> button::Style {
    let h = hovered(status);
    button::Style {
        background: if h { Some(Background::Color(Color { a: 0.18, ..amber() })) } else { None },
        text_color: amber(),
        border: border(amber(), 1.0, 10.0),
        shadow: if h { glow(amber(), 0.35, 14.0) } else { Shadow::default() },
    }
}
