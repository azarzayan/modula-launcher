use std::borrow::Cow;

use freya::{
    animation::{AnimNum, Ease, Function, OnChange, OnCreation, use_animation},
    prelude::*,
};

use crate::{
    components::{Icon, IconType},
    theme::{colors, rounded, text_size},
};

const GRADIENT_INDIGO: Color = Color::from_rgb(99, 102, 241);
const GRADIENT_PURPLE: Color = Color::from_rgb(168, 85, 247);
const GRADIENT_PINK: Color = Color::from_rgb(236, 72, 153);
const ZINC_900: Color = Color::from_rgb(24, 24, 27);
const ZINC_100: Color = Color::from_rgb(244, 244, 245);

#[derive(Clone, PartialEq)]
pub struct ButtonColorful {
    label: Cow<'static, str>,
    width: Size,
    height: Size,
    padding: Gaps,
    corner_radius: CornerRadius,
    font_size: f32,
    enabled: bool,
    border_visible: bool,
    glow: bool,
    on_press: Option<EventHandler<Event<PressEventData>>>,
    key: DiffKey,
}

impl Default for ButtonColorful {
    fn default() -> Self {
        Self::new()
    }
}

impl ButtonColorful {
    pub fn new() -> Self {
        Self {
            label: Cow::Borrowed("Explore Components"),
            width: Size::auto(),
            height: Size::px(40.),
            padding: Gaps::new_symmetric(0., 16.),
            corner_radius: rounded(8.),
            font_size: 14.,
            enabled: true,
            border_visible: true,
            glow: true,
            on_press: None,
            key: DiffKey::None,
        }
    }

    pub fn label(mut self, label: impl Into<Cow<'static, str>>) -> Self {
        self.label = label.into();
        self
    }

    pub fn width(mut self, width: impl Into<Size>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Size>) -> Self {
        self.height = height.into();
        self
    }

    pub fn padding(mut self, padding: impl Into<Gaps>) -> Self {
        self.padding = padding.into();
        self
    }

    pub fn corner_radius(mut self, corner_radius: impl Into<CornerRadius>) -> Self {
        self.corner_radius = corner_radius.into();
        self
    }

    pub fn font_size(mut self, font_size: f32) -> Self {
        self.font_size = font_size;
        self
    }

    pub fn enabled(mut self, enabled: impl Into<bool>) -> Self {
        self.enabled = enabled.into();
        self
    }

    pub fn border_visible(mut self, visible: bool) -> Self {
        self.border_visible = visible;
        self
    }

    pub fn glow(mut self, glow: bool) -> Self {
        self.glow = glow;
        self
    }

    pub fn on_press(
        mut self,
        on_press: impl Into<EventHandler<Event<PressEventData>>>,
    ) -> Self {
        self.on_press = Some(on_press.into());
        self
    }
}

impl KeyExt for ButtonColorful {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for ButtonColorful {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let mut pressing = use_state(|| false);
        let a11y_id = use_a11y();
        let focus = use_focus(a11y_id);

        let enabled = use_reactive(&self.enabled);
        let is_enabled = enabled();
        let active_hover = is_enabled && *hovering.read();

        let hover_memo = use_memo(move || is_enabled && *hovering.read());
        let gradient_anim = use_animation(move |conf| {
            conf.on_change(OnChange::Rerun);
            conf.on_creation(OnCreation::Finish);
            if *hover_memo.read() {
                AnimNum::new(0.40, 0.80)
            } else {
                AnimNum::new(0.80, 0.40)
            }
            .time(320)
            .ease(Ease::Out)
            .function(Function::Cubic)
        });

        let gradient_opacity = if !is_enabled {
            0.35
        } else if *pressing.read() {
            0.90
        } else {
            gradient_anim.read().value()
        };

        let light = colors::is_light();
        let base_bg = if light { ZINC_100 } else { ZINC_900 };
        let text_color = if light { ZINC_900 } else { Color::WHITE };
        let icon_color = if light {
            ZINC_900.with_a(230)
        } else {
            Color::WHITE.with_a(230)
        };

        let border_color = if focus().is_focused() && is_enabled {
            colors::fg_strong()
        } else if active_hover {
            Color::from_argb(135, 216, 180, 254)
        } else if light {
            Color::from_argb(45, 24, 24, 27)
        } else {
            Color::from_argb(72, 255, 255, 255)
        };

        let glow_alpha = if active_hover { 96 } else { 44 };
        let on_press = self.on_press.clone();

        let mut root = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(is_enabled)
            .a11y_role(AccessibilityRole::Button)
            .width(self.width.clone())
            .height(self.height.clone())
            .corner_radius(self.corner_radius)
            .overflow(Overflow::Clip)
            .background(base_bg)
            .center()
            .maybe(self.border_visible, |el| {
                el.border(
                    Border::new()
                        .fill(border_color)
                        .width(1.)
                        .alignment(BorderAlignment::Inner),
                )
            })
            .maybe(self.glow && is_enabled, |el| {
                el.shadow(Shadow::from((
                    0.,
                    3.,
                    16.,
                    0.,
                    Color::from_argb(glow_alpha, 168, 85, 247),
                )))
            })
            .maybe(!is_enabled, |el| el.opacity(colors::disabled_opacity()))
            // Gradient background effect (indigo-500 -> purple-500 -> pink-500)
            .child(
                rect()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::fill())
                    .height(Size::fill())
                    .interactive(false)
                    .opacity(gradient_opacity)
                    .background(
                        LinearGradient::new()
                            .angle(-80.)
                            .stop((GRADIENT_INDIGO, 0.))
                            .stop((GRADIENT_PURPLE, 50.))
                            .stop((GRADIENT_PINK, 100.)),
                    ),
            )
            // Soft blur diffusion matching the Tailwind `blur` layer inside overflow-hidden
            .child(
                rect()
                    .position(Position::new_absolute().top(0.).left(0.))
                    .width(Size::fill())
                    .height(Size::fill())
                    .interactive(false)
                    .backdrop_blur(8.),
            )
            // Content row: crisp label + ArrowUpRight icon
            .child(
                rect()
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .main_align(Alignment::Center)
                    .padding(self.padding)
                    .spacing(8.)
                    .interactive(false)
                    .child(
                        label()
                            .text(self.label.clone())
                            .max_lines(1)
                            .font_size(text_size(self.font_size))
                            .font_weight(FontWeight::SEMI_BOLD)
                            .color(text_color),
                    )
                    .child(
                        Icon::new(IconType::ArrowRight)
                            .size(14.)
                            .rotate(-45.)
                            .color(icon_color),
                    ),
            );

        if is_enabled {
            root = root
                .cursor(CursorIcon::Pointer)
                .on_pointer_down(move |_| pressing.set(true))
                .on_global_pointer_up(move |_| pressing.set(false))
                .on_pointer_over(move |_| hovering.set(true))
                .on_pointer_out(move |_| {
                    hovering.set(false);
                    pressing.set(false);
                })
                .map(on_press, |el, handler| {
                    el.on_press(move |event: Event<PressEventData>| handler.call(event))
                });
        } else {
            root = root.cursor(CursorIcon::NotAllowed);
        }

        root.into_element()
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}
